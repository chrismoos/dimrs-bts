import { createServer, request } from 'node:http';
import { spawn } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const proxyHost = '127.0.0.1';
const proxyPort = 8083;
const upstreamPort = 8082;
const origin = `http://${proxyHost}:${proxyPort}`;
const proxy = createServer((incoming, outgoing) => {
  const forwarded = request({
    hostname: proxyHost,
    port: upstreamPort,
    path: incoming.url,
    method: incoming.method,
    headers: { ...incoming.headers, host: `${proxyHost}:${upstreamPort}`, origin, 'x-forwarded-host': `${proxyHost}:${proxyPort}` },
  }, response => {
    outgoing.writeHead(response.statusCode, response.headers);
    response.pipe(outgoing);
  });
  forwarded.on('error', () => { outgoing.writeHead(502); outgoing.end(); });
  outgoing.on('close', () => forwarded.destroy());
  incoming.pipe(forwarded);
});
proxy.on('upgrade', (incoming, browser, head) => {
  const forwarded = request({
    hostname: proxyHost,
    port: upstreamPort,
    path: incoming.url,
    method: incoming.method,
    headers: { ...incoming.headers, host: `${proxyHost}:${upstreamPort}`, origin,
      'x-forwarded-host': `${proxyHost}:${proxyPort}` },
  });
  forwarded.on('upgrade', (response, upstream, pending) => {
    const headers = response.rawHeaders.reduce((lines, value, index, entries) =>
      index % 2 === 0 ? [...lines, `${value}: ${entries[index + 1]}`] : lines, []);
    browser.write([`HTTP/1.1 ${response.statusCode} ${response.statusMessage}`, ...headers, '', ''].join('\r\n'));
    if (pending.length) browser.write(pending);
    if (head.length) upstream.write(head);
    browser.on('error', () => upstream.destroy());
    upstream.on('error', () => browser.destroy());
    upstream.pipe(browser).pipe(upstream);
  });
  forwarded.on('response', response => {
    response.resume();
    browser.end(`HTTP/1.1 ${response.statusCode} ${response.statusMessage}\r\nConnection: close\r\n\r\n`);
  });
  forwarded.on('error', () => browser.destroy());
  browser.on('close', () => forwarded.destroy());
  forwarded.end();
});
await new Promise((resolve, reject) => { proxy.once('error', reject); proxy.listen(proxyPort, proxyHost, resolve); });
const child = spawn(process.execPath, ['node_modules/@playwright/test/cli.js', 'test'], {
  cwd: fileURLToPath(new URL('../', import.meta.url)),
  env: { ...process.env, IDEN_TEST_URL: origin },
  stdio: 'inherit',
});
child.on('error', error => { console.error(error); process.exitCode = 1; proxy.closeAllConnections(); proxy.close(); });
child.on('exit', code => { process.exitCode = code ?? 1; proxy.closeAllConnections(); proxy.close(); });
