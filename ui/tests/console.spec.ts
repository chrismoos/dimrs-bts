import { test, expect } from '@playwright/test';

test('registered talkgroup signaling queues durably and can be cancelled', async ({ page }) => {
  test.skip(process.env.IDEN_TEST_DISPATCH !== '1', 'Requires a disposable state database with a registered talkgroup.');
  await page.goto('./dispatch');
  await expect(page.locator('.statusbar')).toContainText('Connected');
  await expect(page.locator('h1')).toHaveText('PTT and talkgroups');
  await expect(page.getByRole('button', {name:'Speak to talkgroup', exact:true})).toBeVisible();
  const duration = page.getByLabel('Duration (seconds)');
  await duration.fill('11');
  expect(await duration.evaluate((element: HTMLInputElement) => element.checkValidity())).toBe(false);
  await duration.fill('3');
  await page.getByRole('button', { name: 'Start group signaling', exact: true }).click();
  await expect(page.locator('tbody tr').first()).toContainText('Queued');
  const id = (await page.locator('tbody tr').first().locator('td').first().innerText()).split('\n')[0];
  await page.reload();
  await expect(page.getByRole('button', { name: `End dispatch ${id}`, exact: true })).toBeVisible();
  await page.getByRole('button', { name: `End dispatch ${id}`, exact: true }).click();
  await expect(page.locator('tbody tr').first()).toContainText('Ended');
  await expect(page.getByRole('button', { name: `End dispatch ${id}`, exact: true })).toHaveCount(0);
});

test('real subscriber CRUD, durable events, navigation and disconnect state', async ({ page }) => {
  const errors: string[] = [];
  page.on('pageerror', error => errors.push(error.message));
  await page.goto('./');
  await expect(page.locator('.statusbar')).toContainText('Connected');
  await expect(page.locator('.mark')).toHaveText('DIMRS');
  await page.goto('./subscribers/new');
  const name = `Browser handset ${Date.now()}`;
  const identity = `316${Date.now().toString().slice(-12)}`;
  await page.getByLabel('Name', { exact: true }).fill(name);
  await page.getByLabel('Expected identity type').selectOption('3');
  await page.getByPlaceholder('316010000000001').fill(identity);
  await page.getByLabel('Phone number').fill('1001');
  await page.getByLabel('Allow registration').check();
  await page.getByRole('button', { name: 'Save subscriber' }).click();
  await expect(page.locator('h1')).toHaveText('Subscribers');
  await expect(page.locator('.details')).toContainText(name);
  await page.reload();
  await expect(page.locator('.details')).toContainText(name);
  await page.getByRole('link', { name: 'Edit subscriber', exact: true }).click();
  await expect(page.getByLabel('Name', { exact: true })).toHaveValue(name);
  await expect(page.getByLabel('Phone number')).toHaveValue('1001');
  await page.getByLabel('Phone number').fill('+12025550123');
  await page.getByLabel('Name', { exact: true }).fill(`${name} edited`);
  await page.getByRole('button', { name: 'Save subscriber' }).click();
  await expect(page.locator('.details')).toContainText(`${name} edited`);
  await page.reload();
  await expect(page.locator('.details')).toContainText('+12025550123');
  await page.goto('./subscribers');
  await expect(page.locator('table')).toContainText('+12025550123');
  await page.getByRole('link', {name:`${name} edited`,exact:true}).click();
  await page.getByRole('link', { name: 'Remove subscriber', exact: true }).click();
  await page.getByRole('button', { name: 'Remove subscriber', exact: true }).click();
  await expect(page.locator('table')).not.toContainText(name);
  for (const section of ['channels','phones','events','messages']) {
    await page.goto(`./${section}`);
    await expect(page.locator('main')).toBeVisible();
    await expect(page.locator('[role=alert]')).toHaveCount(0);
  }
  await page.goto('./events');
  await expect(page.locator('table')).toContainText('subscriber');
  await page.routeWebSocket('**/_app/remote/**', socket => socket.close({ code: 4403, reason: 'Test connection rejected' }));
  await page.reload();
  await expect(page.locator('.connection-banner')).toContainText('Connection lost');
  expect(errors).toEqual([]);
});

test('file-radio cell control writes real L3 records and opens raw decode detail', async ({ page }) => {
  test.skip(process.env.IDEN_TEST_FILE_RADIO !== '1', 'Requires a disposable file-output configuration.');
  await page.goto('./');
  await expect(page.locator('.statusbar')).toContainText('Connected');
  try {
    await page.getByRole('button', { name: 'Start cell', exact: true }).click();
    await expect(page.getByRole('button', { name: 'Stop cell', exact: true })).toBeEnabled();
    await page.goto('./messages?broadcasts=show');
    await expect(page.locator('table tbody tr').first()).toContainText('DOWNLINK');
  } finally {
    await page.goto('./overview');
    await page.getByRole('button', { name: 'Stop cell', exact: true }).click();
    await expect(page.locator('.statusbar')).toContainText('STOPPED');
  }
  await page.goto('./messages?broadcasts=show');
  await expect(page.locator('table tbody tr').first()).toContainText('DOWNLINK');
  await page.locator('table tbody tr a').first().click();
  await expect(page.locator('summary').filter({ hasText: /Raw L3 PDU/ })).toBeVisible();
  await expect(page.locator('.details')).toContainText(/Downlink .* · slot/);
  await page.getByText('Show bits', { exact: true }).click();
  await expect(page.locator('details[open] pre')).not.toBeEmpty();
});


test('failed application module shows a readable startup error', async ({ page }) => {
  await page.route('**/_app/immutable/entry/start.*.js', route => route.abort());
  await page.goto('./');
  await expect(page.getByRole('heading', { name: 'DIMRS console could not start' })).toBeVisible();
  await expect(page.locator('[data-svelterust-root] pre')).not.toBeEmpty();
  await expect(page.getByRole('button', { name: 'Reload console' })).toBeVisible();
});

test('SMS recipient accepts a 15-digit IMSI', async ({ page }) => {
  await page.goto('./sms');
  await page.getByRole('button',{name:'Enter IMSI manually',exact:true}).click();
  const recipient = page.getByRole('textbox', { name: 'Recipient IMSI', exact: true });
  await expect(recipient).toHaveAttribute('pattern', '[0-9]{15}');
  await recipient.fill('316010123450001');
  expect(await recipient.evaluate((input: HTMLInputElement) => input.checkValidity())).toBe(true);
  for (const value of ['31601012345000', '31601012345000X']) {
    await recipient.fill(value);
    expect(await recipient.evaluate((input: HTMLInputElement) => input.checkValidity())).toBe(false);
  }
});

test('SMS form queues a durable message through the real API', async ({ page }) => {
  test.skip(!process.env.IDEN_TEST_SMS_IMSI, 'Requires an isolated database with a registered handset.');
  await page.goto('./sms');
  await expect(page.locator('.statusbar')).toContainText('Connected');
  await page.getByRole('button',{name:'Enter IMSI manually',exact:true}).click();
  await page.getByRole('textbox', { name: 'Recipient IMSI', exact: true }).fill(process.env.IDEN_TEST_SMS_IMSI!);
  await page.getByRole('textbox', { name: 'Sender number', exact: true }).fill('1000');
  const text = `Browser SMS ${Date.now()}`;
  await page.getByRole('textbox', { name: 'SMS text', exact: true }).fill(text);
  await page.getByRole('button', { name: 'Queue SMS', exact: true }).click();
  const row = page.locator('tbody tr').filter({ hasText: text });
  await expect(row).toContainText('Queued');
  await expect(page.locator('[role=alert]')).toHaveCount(0);
  await page.reload();
  await expect(row).toContainText('Queued');
  await expect(row).toHaveCount(1);
});

test('handset details show stored IMEI alongside registration results', async ({ page }) => {
  test.skip(!process.env.IDEN_TEST_IMEI, 'Requires a disposable handset with a stored equipment identity.');
  await page.goto('./phones/1');
  await expect(page.locator('.statusbar')).toContainText('Connected');
  await expect(page.locator('dt').filter({hasText: /^IMEI$/}).locator('+ dd')).toHaveText(process.env.IDEN_TEST_IMEI!);
  await expect(page.getByRole('heading', {name:'Registration results', exact:true})).toBeVisible();
  await expect(page.getByText('DISPATCH · REGISTERED', {exact:true})).toBeVisible();
  await expect(page.getByText('INTERCONNECT · REGISTERED', {exact:true})).toBeVisible();
});

test('incoming call queues and cancels through the real API without running a radio', async ({ page }) => {
  test.skip(!process.env.IDEN_TEST_SMS_IMSI, 'Requires an isolated database with a registered handset.');
  await page.goto('./calls');
  await expect(page.locator('.statusbar')).toContainText('Connected');
  await page.getByRole('button',{name:'Enter IMSI manually',exact:true}).click();
  await page.getByRole('textbox', { name: 'Call recipient IMSI', exact: true }).fill(process.env.IDEN_TEST_SMS_IMSI!);
  const caller = String(Date.now()).slice(-10);
  await page.getByRole('textbox', { name: 'Caller number', exact: true }).fill(caller);
  await page.getByRole('button', { name: 'Start incoming call', exact: true }).click();
  const row = page.locator('tbody tr').filter({ hasText: caller });
  await expect(row).toContainText('Queued');
  await row.getByRole('button', { name: /End call/ }).click();
  await expect(row).toContainText('Ended');
  await page.reload();
  await expect(row).toContainText('Canceled before paging');
});

test('record and talkgroup detail routes use the real API',async({page})=>{
 test.skip(!process.env.IDEN_TEST_SMS_IMSI||!process.env.IDEN_TEST_NETWORK,'Requires an isolated registered handset and network.');
 await page.goto('./calls');
 await expect(page.locator('.statusbar')).toContainText('Connected');
 const record=page.locator('tbody tr td a').first();await expect(record).toBeVisible();
 const id=await record.innerText();await record.click();
 await expect(page.locator('h1')).toHaveText(`Call #${id}`);
 await expect(page.getByRole('heading',{name:'Timeline',exact:true})).toBeVisible();
 await expect(page.getByRole('region',{name:'SIP audio diagnostics'})).toBeVisible();
 await expect(page.locator('[role=alert]')).toHaveCount(0);
 await page.goto(`./talkgroups/1?network=${encodeURIComponent(process.env.IDEN_TEST_NETWORK!)}`);
 await expect(page.getByRole('heading',{name:'Talkgroup 1',exact:true})).toBeVisible();
 await expect(page.getByRole('heading',{name:'Registered members',exact:true})).toBeVisible();
 await expect(page.locator('[role=alert]')).toHaveCount(0);
 await expect(page.getByRole('button',{name:'Play test WAV',exact:true})).toBeDisabled();
});

test('native navigation keeps one live socket and bounds overview reads',async({page})=>{
 let reads=0;
 let sockets=0;
 page.on('websocket',socket=>{if(socket.url().includes('/_app/remote/'))sockets++;});
 page.on('request',request=>{if(request.url().endsWith('/ListRecords'))reads++;});
 await page.goto('./overview');
 await expect(page.locator('.statusbar')).toContainText('Connected');
 await expect(page.getByRole('region',{name:'Active operations'})).toBeVisible();
 await expect.poll(()=>reads).toBe(3);
 await page.waitForTimeout(6200);
 expect(reads).toBe(3);
 await page.getByRole('navigation',{name:'Console sections'}).getByRole('link',{name:'Subscribers'}).click();
 await expect(page).toHaveURL(/\/subscribers$/);
 await expect(page.getByRole('heading',{name:'Subscribers',exact:true,level:1})).toBeVisible();
 await page.goBack();
 await expect(page).toHaveURL(/\/overview$/);
 await expect(page.getByRole('region',{name:'Active operations'})).toBeVisible();
 expect(sockets).toBe(1);
 await expect(page.getByRole('alert')).toHaveCount(0);
});


test('bundled third-party notices are available with the console', async ({request}) => {
  const response=await request.get('./THIRD-PARTY-NOTICES.txt');
  expect(response.ok()).toBe(true);
  const notices=await response.text();
  expect(notices).toContain('The Connect Authors');
  expect(notices).toContain('Google Inc.');
  expect(notices).toContain('svelte');
});
