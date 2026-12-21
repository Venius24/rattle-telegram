use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener};
use std::thread;

use telegram::http::parse_response;
use telegram::json::{quote, Json};
use telegram::{next_offset, read_result, Bot, Error, Update};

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

#[test]
fn a_bot_reads_updates_and_replies() {
    let (address, server) = fake_server(vec![
        r#"{"ok":true,"result":[{"update_id":7,"message":{"chat":{"id":-100123},"text":"привет \ud83d\ude00"}},{"update_id":8,"message":{"chat":{"id":5},"photo":[]}}]}"#,
        r#"{"ok":true,"result":{"message_id":1}}"#,
    ]);
    let bot = Bot::new(address, TOKEN).unwrap();

    let updates = bot.get_updates(0, 0).unwrap();
    assert_eq!(updates.len(), 2);
    let message = updates[0].message.as_ref().unwrap();
    assert_eq!(message.chat_id, -100123);
    assert_eq!(message.text, "привет 😀");
    assert!(updates[1].message.is_none());

    bot.send_message(message.chat_id, "a \"b\"\n").unwrap();

    let requests = server.join().unwrap();
    assert!(requests[0].starts_with("POST /bot123:test_TOKEN-1/getUpdates HTTP/1.0\r\n"));
    assert!(requests[1].ends_with(r#"{"chat_id":-100123,"text":"a \"b\"\n"}"#));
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
    let update = |id| Update { id, message: None };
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
    assert_eq!((response.status, response.body.as_str()), (429, "ok"));
}
