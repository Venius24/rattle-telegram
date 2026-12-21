use std::cell::RefCell;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener};
use std::rc::Rc;
use std::thread;

use telegram::http::parse_response;
use telegram::json::{quote, Json};
use telegram::{
    Bot, Dispatcher, Error, InlineKeyboard, InputFile, Markup, ReplyKeyboard, SendOptions, Update, UpdateKind,
    escape_html, next_offset, read_result, read_updates,
};

const TOKEN: &str = "123:test_TOKEN-1";

/// Answers one connection per body, and returns the requests that it got.
fn fake_server(bodies: Vec<&'static str>) -> (SocketAddr, thread::JoinHandle<Vec<String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let handle = thread::spawn(move || {
        let mut requests = Vec::new();
        for body in bodies {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = Vec::new();
            let mut chunk = [0u8; 1024];
            loop {
                let count = stream.read(&mut chunk).unwrap();
                request.extend_from_slice(&chunk[..count]);
                let text = String::from_utf8_lossy(&request);
                if let Some((head, sent)) = text.split_once("\r\n\r\n") {
                    let length: usize = head
                        .lines()
                        .find_map(|line| line.strip_prefix("Content-Length: "))
                        .unwrap()
                        .parse()
                        .unwrap();
                    if sent.len() >= length {
                        break;
                    }
                }
            }
            requests.push(String::from_utf8(request).unwrap());
            let reply = format!("HTTP/1.0 200 OK\r\nContent-Length: {}\r\n\r\n{}", body.len(), body);
            stream.write_all(reply.as_bytes()).unwrap();
        }
        requests
    });
    (address, handle)
}

/// A message of chat 5, with the given extra fields.
fn update(id: i64, fields: &str) -> Update {
    let text = format!(r#"[{{"update_id":{},"message":{{"message_id":{},"chat":{{"id":5,"type":"group"}},{}}}}}]"#, id, id, fields);
    read_updates(&Json::parse(&text).unwrap()).unwrap().remove(0)
}

fn press(data: &str) -> Update {
    let text = format!(r#"[{{"update_id":9,"callback_query":{{"id":"q1","from":{{"id":1,"first_name":"A"}},"data":"{}"}}}}]"#, data);
    read_updates(&Json::parse(&text).unwrap()).unwrap().remove(0)
}

const SENT: &str = r#"{"ok":true,"result":{"message_id":1,"chat":{"id":5,"type":"private"}}}"#;

#[test]
fn a_bot_reads_updates_and_replies() {
    let (address, server) = fake_server(vec![
        r#"{"ok":true,"result":[{"update_id":7,"message":{"message_id":3,"chat":{"id":-100123,"type":"supergroup","title":"T"},"text":"привет \ud83d\ude00"}},{"update_id":8,"poll":{}}]}"#,
        SENT,
    ]);
    let bot = Bot::new(address, TOKEN).unwrap();

    let updates = bot.get_updates(0, 0).unwrap();
    assert_eq!(updates.len(), 2);
    let UpdateKind::Message(message) = &updates[0].kind else { panic!("not a message") };
    assert_eq!((message.id, message.chat.id), (3, -100123));
    assert_eq!(message.text.as_deref(), Some("привет 😀"));
    assert!(matches!(updates[1].kind, UpdateKind::Other));

    bot.reply(message, "a \"b\"\n").unwrap();

    let requests = server.join().unwrap();
    assert!(requests[0].starts_with("POST /bot123:test_TOKEN-1/getUpdates HTTP/1.0\r\n"));
    assert!(requests[1].ends_with(r#"{"chat_id":-100123,"text":"a \"b\"\n","reply_parameters":{"message_id":3}}"#));
}

#[test]
fn keyboards_keep_their_rows() {
    let inline = InlineKeyboard::new().button("a", "1").button("b", "2").row().url("c", "https://example.com");
    assert_eq!(
        inline.to_json().dump(),
        r#"{"inline_keyboard":[[{"text":"a","callback_data":"1"},{"text":"b","callback_data":"2"}],[{"text":"c","url":"https://example.com"}]]}"#
    );
    let reply = ReplyKeyboard::new().button("x").row().row().one_time();
    assert_eq!(
        reply.to_json().dump(),
        r#"{"keyboard":[[{"text":"x"}]],"resize_keyboard":true,"one_time_keyboard":true}"#
    );
    assert_eq!(Markup::Remove.to_json().dump(), r#"{"remove_keyboard":true}"#);
    assert_eq!(escape_html("<a&b>"), "&lt;a&amp;b&gt;");
}

#[test]
fn commands_are_taken_apart() {
    let UpdateKind::Message(message) = update(1, r#""text":"/say@my_bot  hello  there ""#).kind else { panic!() };
    assert_eq!(message.command(), Some(("say", Some("my_bot"), "hello  there")));
    assert_eq!(message.command_args(), "hello  there");
    for text in [r#""text":"/""#, r#""text":"say""#, r#""photo":[]"#] {
        let UpdateKind::Message(message) = update(1, text).kind else { panic!() };
        assert_eq!(message.command(), None, "{}", text);
    }
}

#[test]
fn the_first_matching_handler_runs() {
    // Handlers that only record their names call nothing, so no server is needed.
    let bot = Bot::new("127.0.0.1:1".parse().unwrap(), TOKEN).unwrap();
    let seen = Rc::new(RefCell::new(Vec::new()));
    let note = |name: &'static str| {
        let seen = Rc::clone(&seen);
        move || {
            seen.borrow_mut().push(name);
            Ok::<(), Error>(())
        }
    };

    let mut dispatcher = Dispatcher::new();
    dispatcher.set_username("my_bot");
    let start = note("start");
    dispatcher.command("start", move |_, _| start());
    let help = note("help");
    dispatcher.text_is("Help", move |_, _| help());
    let long = note("long");
    dispatcher.message(|m| m.text.as_ref().is_some_and(|t| t.len() > 20), move |_, _| long());
    let text = note("text");
    dispatcher.text(move |_, _| text());
    let photo = note("photo");
    dispatcher.photo(move |_, _| photo());
    let vote = note("vote");
    dispatcher.callback("vote:", move |_, _| vote());

    for fields in [
        r#""text":"/start now""#,
        r#""text":"/start@MY_BOT""#,
        r#""text":"/start@other_bot""#,
        r#""text":"Help""#,
        r#""text":"a text that is rather long""#,
        r#""photo":[{"file_id":"p","width":2,"height":3}]"#,
    ] {
        assert!(dispatcher.dispatch(&bot, &update(1, fields)).unwrap(), "{}", fields);
    }
    assert!(!dispatcher.dispatch(&bot, &update(1, r#""document":{"file_id":"d"}"#)).unwrap());
    assert!(dispatcher.dispatch(&bot, &press("vote:up")).unwrap());
    assert!(!dispatcher.dispatch(&bot, &press("other")).unwrap());

    assert_eq!(*seen.borrow(), ["start", "start", "text", "help", "long", "photo", "vote"]);
}

#[test]
fn an_uploaded_file_goes_as_multipart() {
    let (address, server) = fake_server(vec![SENT]);
    let bot = Bot::new(address, TOKEN).unwrap();
    // The data holds the boundary, so another one has to be picked.
    let data = b"--rattle-telegram-boundary--".to_vec();
    let file = InputFile::Upload { name: String::from("a\"\r\nb.txt"), data };
    let options = SendOptions::new().reply_to(4);
    bot.send_document(5, &file, "cap", &options).unwrap();

    let request = server.join().unwrap().remove(0);
    assert!(request.contains("Content-Type: multipart/form-data; boundary=rattle-telegram-boundaryx\r\n"));
    assert!(request.contains("name=\"chat_id\"\r\n\r\n5\r\n"));
    assert!(request.contains("name=\"caption\"\r\n\r\ncap\r\n"));
    assert!(request.contains("name=\"reply_parameters\"\r\n\r\n{\"message_id\":4}\r\n"));
    assert!(request.contains("name=\"document\"; filename=\"a___b.txt\"\r\n"));
    assert!(request.ends_with("\r\n\r\n--rattle-telegram-boundary--\r\n--rattle-telegram-boundaryx--\r\n"));
}

#[test]
fn a_file_is_downloaded() {
    let (address, server) = fake_server(vec![r#"{"ok":true,"result":{"file_path":"documents/a.txt"}}"#, "bytes"]);
    let bot = Bot::new(address, TOKEN).unwrap();
    let path = bot.get_file("f").unwrap();
    assert_eq!(bot.download(&path).unwrap(), b"bytes");
    assert!(server.join().unwrap()[1].starts_with("GET /file/bot123:test_TOKEN-1/documents/a.txt HTTP/1.0\r\n"));
}

#[test]
fn what_could_change_a_request_is_refused() {
    // These fail before anything is sent, so no server is needed.
    let bot = Bot::new("127.0.0.1:1".parse().unwrap(), TOKEN).unwrap();
    for path in ["", "a b", "a\r\nHost: x", "../x", "ü"] {
        assert!(matches!(bot.download(path), Err(Error::Config(_))), "{:?}", path);
    }
    for method in ["", "a/b", "getMe HTTP/1.0"] {
        assert!(matches!(bot.call(method, &Json::Null), Err(Error::Config(_))), "{:?}", method);
    }
}

#[test]
fn api_errors_carry_retry_after() {
    let body = r#"{"ok":false,"error_code":429,"description":"Too Many Requests","parameters":{"retry_after":3}}"#;
    match read_result(body) {
        Err(Error::Api { code: 429, retry_after: Some(3), .. }) => {}
        other => panic!("unexpected: {:?}", other),
    }
}

#[test]
fn unsafe_settings_are_refused() {
    assert!(Bot::new("8.8.8.8:8081".parse().unwrap(), TOKEN).is_err());
    let local: SocketAddr = "127.0.0.1:8081".parse().unwrap();
    for token in ["", "123", ":abc", "123:", "12a:abc", "123:ab/c", "123:ab\r\nHost: x", "123:ab c"] {
        assert!(Bot::new(local, token).is_err(), "accepted {:?}", token);
    }
}

#[test]
fn errors_do_not_show_the_token() {
    // Nothing listens on the port once the listener is dropped.
    let address = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    let error = Bot::new(address, TOKEN).unwrap().get_me().unwrap_err();
    assert!(!format!("{} {:?}", error, error).contains("test_TOKEN"));
}

#[test]
fn offsets_only_grow() {
    let update = |id| Update { id, kind: UpdateKind::Other };
    assert_eq!(next_offset(0, &update(7)), 8);
    assert_eq!(next_offset(8, &update(3)), 8);
    assert_eq!(next_offset(0, &update(i64::MAX)), i64::MAX);
}

#[test]
fn json_accepts_what_it_should() {
    let value = Json::parse(r#" {"a":[1,-2.5e+3,true,null,"\u0041\/"],"b":{}} "#).unwrap();
    let items = value.get("a").unwrap().as_array().unwrap();
    assert_eq!(items[0].as_i64(), Some(1));
    assert_eq!(items[1].as_i64(), None);
    assert_eq!(items[4].as_str(), Some("A/"));
}

#[test]
fn json_refuses_broken_input() {
    for text in [
        "", "{", "[1,]", "{\"a\":}", "{a:1}", "01", "-", "1.", "1e", "tru", "\"", "\"\\x\"", "\"\\ud800\"",
        "\"\\udc00\"", "\"\\ud800\\u0041\"", "\"\\u+041\"", "\"\n\"", "1 2", "\"\\u00é\"",
    ] {
        assert_eq!(Json::parse(text), None, "accepted {:?}", text);
    }
}

#[test]
fn json_limits_nesting() {
    let nested = |depth: usize| format!("{}{}", "[".repeat(depth), "]".repeat(depth));
    assert!(Json::parse(&nested(60)).is_some());
    assert!(Json::parse(&nested(100_000)).is_none());
}

#[test]
fn quoted_text_reads_back() {
    let text: String = (0..300).filter_map(char::from_u32).chain("юникод 😀".chars()).collect();
    assert_eq!(Json::parse(&quote(&text)).unwrap().as_str(), Some(text.as_str()));
}

#[test]
fn http_refuses_cut_or_broken_responses() {
    assert!(parse_response(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nab").is_err());
    assert!(parse_response(b"HTTP/1.1 200 OK\r\n").is_err());
    assert!(parse_response(b"SMTP 200\r\n\r\n").is_err());
    let response = parse_response(b"HTTP/1.1 429 Too Many\r\ncontent-length: 2\r\n\r\nokEXTRA").unwrap();
    assert_eq!((response.status, response.body.as_slice()), (429, b"ok".as_slice()));
}
