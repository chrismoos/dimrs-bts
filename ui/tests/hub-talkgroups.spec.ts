import {test,expect} from '@playwright/test';

const endpoint=process.env.PTT_TEST_ENDPOINT;
const credential=process.env.PTT_TEST_SITE_A;
const group=process.env.PTT_TEST_GROUP_NAME;
test.skip(!endpoint||!credential||!group,'Requires an isolated running hub, console and a disposable site credential.');

test('console connects, maps a local group, retains credentials privately, and removes the mapping',async({page})=>{
  await page.goto('./hub-talkgroups');
  await expect(page.getByRole('heading',{name:'Hub connection',exact:true})).toBeVisible();
  await page.getByLabel('Hub control endpoint',{exact:true}).fill(endpoint!);
  await page.getByLabel('Site PTT credential',{exact:true}).fill(credential!);
  await page.getByRole('button',{name:'Save and connect',exact:true}).click();
  await expect(page.getByText('Ready',{exact:true})).toBeVisible({timeout:10000});
  await expect(page.getByLabel('Site PTT credential',{exact:true})).toHaveValue('');
  await page.getByRole('combobox',{name:'Hub talkgroup',exact:true}).selectOption({label:`${group} · Private`});
  await page.getByLabel('Local talkgroup ID',{exact:true}).fill('5');
  await page.getByRole('button',{name:'Add / update mapping',exact:true}).click();
  await expect(page.getByRole('cell',{name:'5',exact:true})).toBeVisible();
  await expect(page.getByRole('cell',{name:'Listen and transmit',exact:true})).toBeVisible({timeout:10000});
  await page.reload();
  await expect(page.getByRole('cell',{name:'5',exact:true})).toBeVisible();
  await expect(page.getByLabel('Hub control endpoint',{exact:true})).toHaveValue(endpoint!);
  await expect(page.getByLabel('Site PTT credential',{exact:true})).toHaveValue('');
  await expect(page.getByLabel('Site PTT credential',{exact:true})).toHaveAttribute('placeholder','Saved — leave blank to keep it');
  await page.getByRole('button',{name:'Remove mapping',exact:true}).click();
  await expect(page.getByRole('cell',{name:'No shared mappings. All talkgroups use local arbitration.',exact:true})).toBeVisible();
  await page.getByRole('button',{name:'Disconnect hub',exact:true}).click();
  await expect(page.getByText('Not connected',{exact:true})).toBeVisible();
});
