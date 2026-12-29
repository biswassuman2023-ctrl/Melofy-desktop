// Answers on the pipe of Discord and prints what arrives, for the ignored test in
// crates/melofy-extras/tests/company.rs. Discord itself must not run. Ends when Melofy leaves.
const net = require('net');
const frame = (kind, value) => {
    const text = Buffer.from(JSON.stringify(value)), head = Buffer.alloc(8);
    head.writeUInt32LE(kind, 0); head.writeUInt32LE(text.length, 4);
    return Buffer.concat([head, text]);
};
const server = net.createServer((pipe) => {
    let all = Buffer.alloc(0);
    pipe.on('error', () => {});
    pipe.on('close', () => { console.log('closed'); process.exit(0); });
    pipe.on('data', (part) => {
        all = Buffer.concat([all, part]);
        while (all.length >= 8 && all.length >= 8 + all.readUInt32LE(4)) {
            const kind = all.readUInt32LE(0), length = all.readUInt32LE(4);
            const value = JSON.parse(all.subarray(8, 8 + length));
            all = all.subarray(8 + length);
            console.log(kind, JSON.stringify(value));
            if (kind === 0) pipe.write(frame(1, { cmd: 'DISPATCH', evt: 'READY', data: { v: 1 } }));
            if (kind === 1) pipe.write(frame(1, { cmd: value.cmd, evt: null, nonce: value.nonce, data: {} }));
        }
    });
});
server.listen('\\\\.\\pipe\\discord-ipc-0', () => console.log('waiting'));
setTimeout(() => process.exit(1), 60000).unref();
