"""One bounded, private HTTP + WebSocket fixture. No provider or account."""
import base64
import hashlib
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
from threading import Event, Timer

received = Event()
finished = Event()


class Peer(BaseHTTPRequestHandler):
    protocol_version = 'HTTP/1.1'

    def log_message(self, *args):
        pass

    def reply(self, status, data, **headers):
        self.send_response(status)
        self.send_header('content-length', str(len(data)))
        self.send_header('x-request-id', 'req_local')
        self.send_header('x-client-port', str(self.client_address[1]))
        for k, v in headers.items():
            self.send_header(k, v)
        self.end_headers()
        self.wfile.write(data)

    def do_POST(self):
        assert self.headers['authorization'] == 'Bearer local-only'
        raw = self.rfile.read(int(self.headers.get('content-length', 0)))
        if self.path == '/v1/responses/release/cancel':
            received.set()
            return self.reply(200, b'{"id":"release"}')
        if self.path == '/v1/responses/retry/cancel':
            return self.reply(429, b'{"message":"please stop"}')
        if self.path == '/v1/responses/redirect/cancel':
            return self.reply(307, b'', Location='/v1/unexpected')
        assert self.path == '/v1/responses'
        body = json.loads(raw)
        assert body['input'] == 'hello'
        if not body.get('stream'):
            return self.reply(200, b'{"id":"r","usage":{"input_tokens_details":{"cached_tokens":7}}}')
        self.send_response(200)
        self.send_header('Content-Type', 'text/event-stream')
        self.send_header('Transfer-Encoding', 'chunked')
        self.end_headers()
        for msg in (b'{"type":"response.output_text.delta","delta":"a"}', b'{"type":"response.completed"}'):
            data = b'data: ' + msg + b'\n\n'
            self.wfile.write(b'%x\r\n' % len(data) + data + b'\r\n')
            assert received.wait(6), "Rust client did not consume SSE incrementally"
        self.wfile.write(b'0\r\n\r\n')

    def do_GET(self):
        assert self.headers['authorization'] == 'Bearer local-only'
        assert self.headers['upgrade'].lower() == 'websocket'
        assert self.path == '/v1/responses'
        key = self.headers['sec-websocket-key'] + '258EAFA5-E914-47DA-95CA-C5AB0DC85B11'
        accept = base64.b64encode(hashlib.sha1(key.encode()).digest()).decode()
        self.send_response(101)
        self.send_header('Upgrade', 'websocket')
        self.send_header('Connection', 'Upgrade')
        self.send_header('Sec-WebSocket-Accept', accept)
        self.end_headers()
        self.close_connection = True
        self.connection.settimeout(6)
        def expect(lane):
            opcode, size = self.rfile.read(2)
            assert opcode == 0x81 and size & 128 and size & 127 < 126
            mask = self.rfile.read(4)
            data = bytes(v ^ mask[i % 4] for i, v in enumerate(self.rfile.read(size & 127)))
            assert json.loads(data) == {'input': 'hello', 'type': 'response.create', 'stream_id': lane}

        def emit(event, lane):
            data = json.dumps({'type': event, 'stream_id': lane}).encode()
            self.wfile.write(bytes((0x81, len(data))) + data)

        expect('a')
        emit('response.created', 'a')
        expect('b')
        emit('response.completed', 'b')
        emit('response.completed', 'a')
        expect('done')
        self.wfile.write(bytes((0x88, 5, 3, 232)) + b'bye')
        self.rfile.read(2)
        finished.set()


with ThreadingHTTPServer(('127.0.0.1', 0), Peer) as server:
    server.timeout = 0.2
    watchdog = Timer(20, finished.set)
    watchdog.start()
    try:
        print(server.server_port, flush=True)
        while not finished.is_set():
            server.handle_request()
    finally:
        watchdog.cancel()
