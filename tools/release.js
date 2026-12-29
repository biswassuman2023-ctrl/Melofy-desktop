// Makes a release: the installer, and the signed text by which installed copies find it.
//
//   node tools/release.js [--notes "One sentence"] [--key FILE] [--out FOLDER]
//                         [--version 1.2.3] [--no-build]
//
// The result lies in dist/release. Nothing is uploaded; docs/RELEASE.md says how.
// --version is for tests: it names the installer only, the program keeps its own number.
const { execFileSync } = require('child_process');
const fs = require('fs'), path = require('path'), zlib = require('zlib'), crypto = require('crypto');
const root = path.join(__dirname, '..');
const args = process.argv.slice(2);
const option = (name, usual) => { const at = args.indexOf(name); return at < 0 ? usual : args[at + 1]; };
const own = fs.readFileSync(path.join(root, 'Cargo.toml'), 'utf8').match(/^version = "(.+)"/m)[1];
const version = option('--version', own);
const key = option('--key', path.join(root, '..', 'Melofy-Keys', 'melofy-update-key.pem'));
const out = path.resolve(option('--out', path.join(root, 'dist', 'release')));
const programs = path.join(root, 'target', 'release');

// No folder of this computer may stand in the programs.
if (!args.includes('--no-build')) {
    const map = `--remap-path-prefix=${root}=melofy`;
    const env = { ...process.env, CARGO_ENCODED_RUSTFLAGS: map, CARGO_INCREMENTAL: '0' };
    for (const name of ['melofy-desktop', 'melofy-setup']) {
        execFileSync('cmd', ['/c', path.join(root, 'dev.cmd'), 'build', '--release', '--locked', '-p', name], { env, stdio: 'inherit', cwd: root });
    }
}
const melofy = fs.readFileSync(path.join(programs, 'melofy.exe'));
const setup = fs.readFileSync(path.join(programs, 'melofy-setup.exe'));
for (const [name, bytes] of [['melofy.exe', melofy], ['melofy-setup.exe', setup]]) {
    for (const own of [root, root.replace(/\\/g, '/'), require('os').homedir()]) {
        for (const kind of ['latin1', 'utf16le']) {
            if (bytes.includes(Buffer.from(own, kind))) throw new Error(`${name} contains ${own}`);
        }
    }
}

// With another manifest, or a second one, Windows might not open the installer at all.
const manifests = setup.toString('latin1').match(/<assembly [^]*?<\/assembly>/g) ?? [];
if (manifests.length !== 1 || !manifests[0].includes('Common-Controls')) throw new Error(`melofy-setup.exe has ${manifests.length} manifests`);

const files = [['melofy.exe', melofy], ['licences.txt', Buffer.from(require('./notices.js').notices())], ['uninstall.exe', setup]];
const list = Buffer.from(JSON.stringify({ version, files: files.map(([name, bytes]) => ({ name, size: bytes.length })) }));
const count = Buffer.alloc(4); count.writeUInt32LE(list.length);
const packed = zlib.deflateSync(Buffer.concat([count, list, ...files.map(([, bytes]) => bytes)]), { level: 9 });
const tail = Buffer.alloc(16); tail.writeBigUInt64LE(BigInt(packed.length)); tail.write('MELOFYP1', 8, 'latin1');
const installer = Buffer.concat([setup, packed, tail]);

const file = `melofy-setup-${version}.exe`;
const signed = JSON.stringify({ version, file, size: installer.length, sha256: crypto.createHash('sha256').update(installer).digest('hex'), notes: option('--notes', '') });
const privateKey = crypto.createPrivateKey(fs.readFileSync(key));
const point = crypto.createPublicKey(privateKey).export({ format: 'jwk' });
const half = Buffer.concat([point.x, point.y].map((part) => Buffer.from(part, 'base64url'))).toString('hex');
if (half !== fs.readFileSync(path.join(root, 'crates/melofy-update/src/key.pub'), 'utf8').trim()) throw new Error('This is not the key that Melofy knows.');
const signature = crypto.sign('sha256', Buffer.from('Melofy update 1\n' + signed), { key: privateKey, dsaEncoding: 'ieee-p1363' }).toString('base64');

fs.mkdirSync(out, { recursive: true });
fs.writeFileSync(path.join(out, file), installer);
fs.writeFileSync(path.join(out, 'update.json'), JSON.stringify({ signed, signature }));
console.log(`${path.join(out, file)}  ${(installer.length / 1e6).toFixed(1)} MB, melofy.exe ${(melofy.length / 1e6).toFixed(1)} MB`);
