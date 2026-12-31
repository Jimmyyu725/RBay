// Optional headless browser integration. Uses a private directory, a loopback
// server and a strict Docker fixture. Never connects to a real NAS or Docker.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const {spawn} = require('node:child_process');
const {once} = require('node:events');
const {createServer} = require('node:net');
const {randomBytes} = require('node:crypto');
const {setTimeout: delay} = require('node:timers/promises');
const {chromium} = require('playwright');
const root = path.resolve(__dirname,'..');
const staging=path.join(root,'target');
fs.mkdirSync(staging,{recursive:true});
const work = fs.mkdtempSync(path.join(staging,'console-e2e-'));
const share = path.join(work,'files');
fs.mkdirSync(share);
const fixture = path.join(root,'agent/tests/fixtures');
fs.accessSync(path.join(fixture,'docker'),fs.constants.X_OK);
const secret=randomBytes(32).toString('hex');
const audit=process.env.RBAY_TEST_ARTIFACTS;
if (audit) fs.mkdirSync(audit,{recursive:true});

async function start(write){
  const socket=createServer().listen(0,'127.0.0.1');
  await once(socket,'listening');
  const port=socket.address().port;
  socket.close();await once(socket,'close');
  const child=spawn(path.join(root,'agent/target/debug/rbay-agent'),[],{
    env:{PATH:fixture+':/usr/bin:/bin',RBAY_TOKEN:secret,RBAY_WEB:'1',RBAY_PORT:String(port),
         RBAY_FILES_ROOT:share,RBAY_FILES_WRITE:write?'1':'0',RBAY_DOCKER:'1',
         RBAY_MANAGE:write?'containers':'',RBAY_FIXTURE:work},stdio:['ignore','ignore','pipe']
  });
  let logs='';
  child.stderr.on('data',buf=>{logs+=String(buf)});
  const url='http://127.0.0.1:'+port;
  const deadline=Date.now()+10000;
  while(!logs.includes('listening on '+url)){
    if(child.exitCode!==null||Date.now()>deadline){child.kill();throw Error('agent did not start')}
    await delay(50);
  }
  return {url,stop:async()=>{
    const exit=once(child,'exit');child.kill('SIGTERM');await exit;
    assert(!logs.includes(secret));
  }};
}

async function exercise(browser,write){
  const server=await start(write);
  const context=await browser.newContext({viewport:{width:1280,height:840},acceptDownloads:true});
  try{
    const page=await context.newPage();
    const errors=[];
    page.on('pageerror',e=>errors.push(e.message));
    page.on('console',m=>{if(m.type()==='error'&&!/status of (401|404|409|422|507)/.test(m.text())) errors.push(m.text().slice(0,130))});
    page.on('request',req=>{assert(!req.url().includes(secret));assert(req.url().startsWith(server.url+'/')||req.url().startsWith('blob:'+server.url))});
    page.setDefaultTimeout(6500);
    const button=(s,container=page)=>container.getByRole('button',{name:s,exact:true});
    const nav=async id=>{await page.locator('[data-page="'+id+'"]').click()};
    const screen=async name=>{if(audit)await page.screenshot({path:path.join(audit,name+'.png'),fullPage:true})};
    const login=async key=>{await page.locator('#token').fill(key);await page.locator('#connect').click()};
    await page.goto(server.url+'/console/?lang=en');
    await page.locator('#choose select').waitFor();
    await login('not-a-real-token');
    await page.locator('#login-error:not(:empty)').waitFor();
    await login(secret);
    await page.locator('.metric').first().waitFor();
    await page.locator('.plot polyline').first().waitFor();
    await screen('overview');
    await page.locator('#refresh').click();
    assert(await page.evaluate(()=>{const ids=[...document.querySelectorAll('[id]')].map(n=>n.id);return new Set(ids).size===ids.length}));
    assert.equal(await page.locator('.metric').count(),4);
    assert.equal(await page.locator('select option').count(),13);
    await page.locator('select').selectOption('zh-Hans');
    await page.getByRole('heading',{name:'系统概览'}).waitFor();
    await page.locator('select').selectOption('en');
    await nav('files');
    await page.locator('.crumbs').waitFor();
    if(write){
      await button('New folder').click();
      await page.locator('#name').fill('Photos');
      await page.locator('#apply').click();
      await button('Photos').click();
      await page.locator('.crumbs').getByText('Photos').waitFor();
      const input=page.locator('#picker');
      const payload=Buffer.from('original data');
      await input.setInputFiles({name:'sample.txt',mimeType:'text/plain',buffer:payload});
      await page.locator('.entries').getByText('sample.txt').waitFor();
      await screen('files');
      const downloaded=page.waitForEvent('download');
      await button('Download').click();
      assert.deepEqual(fs.readFileSync(await (await downloaded).path()),payload);
      await button('Rename').click();
      await page.locator('#name').fill('renamed.txt');await page.locator('#apply').click();
      await page.locator('.entries').getByText('renamed.txt').waitFor();
      await button('Move to trash').click();await page.locator('#cancel').click();
      assert(fs.existsSync(path.join(share,'Photos/renamed.txt')));
      await button('Move to trash').click();await page.locator('#apply').click();
      await page.locator('.empty').waitFor();
      await nav('trash');await button('Restore').click();await page.locator('#apply').click();
      await page.locator('.empty').waitFor();
      assert.deepEqual(fs.readFileSync(path.join(share,'Photos/renamed.txt')),payload);
      // Another client moved the folder. Recover from the stale location without logout.
      fs.renameSync(path.join(share,'Photos'),path.join(share,'Library'));
      await nav('files');
      await button('Root').click();
      await button('Library').waitFor();
      await nav('storage');
      await page.locator('.policy input').nth(0).fill('72');
      await button('Save changes').click();
      await page.locator('#feedback').getByText('Done').waitFor();
      assert.equal(JSON.parse(fs.readFileSync(path.join(share,'.rbay/policy.json'))).warnPercent,72);
      await screen('storage');
      await nav('containers');
      const ephemeral=page.locator('.entry').filter({hasText:'rbay-ephemeral'});
      await button('Restart',ephemeral).click();
      await page.locator('#apply').click();
      await page.locator('#feedback').getByText(/--rm/).waitFor();
      assert(!fs.existsSync(path.join(work,'state')));
      const target=page.locator('.entry').filter({hasText:'rbay-test'});
      await button('Stop',target).click();
      await page.locator('#cancel').click();
      assert(!fs.existsSync(path.join(work,'state')));
      await button('Stop',target).click();
      await page.locator('#apply').click();
      await button('Start',target).waitFor();
      assert.equal(fs.readFileSync(path.join(work,'state'),'utf8').trim(),'exited');
    }else{
      assert.equal(await button('Upload').count(),0);
      assert.equal(await button('New folder').count(),0);
      await nav('storage');
      await page.locator('.policy input').first().waitFor();
      assert(await page.locator('.policy input').first().isDisabled());
      await nav('containers');
      await page.locator('.entries .entry').first().waitFor();
      assert.equal(await button('Stop').count(),0);
    }
    await page.setViewportSize({width:390,height:844});
    await page.locator('select').selectOption('de');
    await page.locator('.entries .entry').first().waitFor();
    assert(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth));
    await screen('compact');
    await page.locator('#logout').click();
    await page.locator('#gate').waitFor();
    assert.equal(await page.locator('#token').inputValue(),'');
    assert.equal(await page.locator('#page').innerText(),'');
    assert.equal(await page.evaluate(()=>localStorage.length+sessionStorage.length),0);
    assert.deepEqual(errors,[]);
    console.log(write?'Browser: upload, download, rename, recycle, restore, reserve policy, Docker confirmation OK':'Browser: read-only UI, logout and no persisted credentials OK');
  }finally{
    await context.close();
    await server.stop();
  }
}

(async()=>{
  let browser;
  try{
    browser=await chromium.launch({headless:true,channel:process.env.RBAY_BROWSER_CHANNEL||'chrome'});
    await exercise(browser,true);
    await exercise(browser,false);
  }finally{
    await browser?.close();
    fs.rmSync(work,{force:true,recursive:true});
  }
})().catch(e=>{console.error(String(e).replaceAll(secret,'[redacted]'));process.exitCode=1});
