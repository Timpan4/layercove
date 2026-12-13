import type { Page } from '@playwright/test';
import { test, expect } from './test';

test.use({ serviceWorkers: 'block' });

async function fixture(page:Page, permissions = ['library:read_own'], loggedIn = true) {
  const calls:string[] = [];
  const actions:string[] = [];
  if (loggedIn) await page.addInitScript(() => sessionStorage.setItem('auth_token','test-session'));
  await page.routeWebSocket(u=>u.pathname.startsWith('/api/'), ws=>ws.close());
  await page.route(u=>u.pathname.startsWith('/api/'), async route=>{
    const request=route.request();
    const path = new URL(request.url()).pathname.replace(/\/$/,'').slice(7);
    calls.push(path);
    const user = {id: 42, username:'test-user',auth_source:'local',permissions,groups:[],is_admin:false};
    const link={id:1,name:'Legacy entry',url:'data:text/plain,unexpected',open_in_new_tab:true};
    const rows:Record<string,unknown> = {
      '/auth/status':{auth_enabled:true,requires_setup:false},
      '/auth/advanced-auth/status':{advanced_auth_enabled:false,local_login_enabled:true},
      '/auth/me':user,
      '/auth/login':{access_token:'test-session',user},
      '/auth/ws-token':{token:'fake-ws'},
      '/auth/media-token':{token:'fake-media'},
      '/settings':{check_updates:false,user_notifications_enabled:false},
      '/external-links':[link,{...link,id:2,name:'Workshop',url:'https://example.test/'}],
      '/external-links/1':link,
      '/printers':[{id:1,name:'Example printer'}],
      '/smart-plugs':[{id:9,printer_id:1,plug_type:'tasmota',enabled:true,name:'Bench'}],
      '/smart-plugs/9/status':{state:'OFF',reachable:true},
      '/spoolbuddy/devices':[{device_id:'station',online:true}],
      '/library/stats':{total_files:0,total_folders:0,total_size_bytes:0},
    };
    if(path==='/smart-plugs/9/control') actions.push(request.postDataJSON().action);
    await route.fulfill({json:rows[path]??[]});
  });
  return {calls,actions};
}

test('limited users cannot load stats through a saved view or URL', async ({ page })=>{
  const {calls}=await fixture(page);
  await page.addInitScript(()=>localStorage.setItem('defaultView','/stats'));
  await page.goto('/');
  await expect(page.getByRole('main')).toBeVisible();
  await expect(page.getByRole('link',{name:'Printers',exact:true})).toHaveAttribute('aria-current','page',{timeout:2000});
  await page.goto('/stats');
  await expect(page).toHaveURL(/\/$/,{timeout:2000});
  expect(calls.some(p=>p.startsWith('/stats'))).toBe(false);
});

test('disabled notifications cannot be selected by a saved default', async ({page})=>{
  const {calls}=await fixture(page,['notifications:user_email']);
  await page.addInitScript(()=>localStorage.setItem('defaultView','/notifications'));
  await page.goto('/');
  await expect(page.getByRole('main')).toBeVisible();
  await expect(page.getByRole('link',{name:'Printers',exact:true})).toHaveAttribute('aria-current','page',{timeout:2000});
  await expect(page).toHaveURL(/\/$/);
  expect(calls).not.toContain('/user-notifications/preferences');
});

test('a trailing slash preserves SPA navigation, active state and access via own-only permissions',async ({page})=>{
  await fixture(page);
  await page.goto('/files');
  await expect(page.getByRole('main')).toBeVisible();
  await page.evaluate(()=>{const a = document.createElement('a');a.href='/files/';document.body.appendChild(a);a.click()});
  await expect(page).toHaveURL(/\/files\/?$/);
  await expect(page.getByRole('link',{name:'File Manager',exact:true})).toHaveAttribute('aria-current','page',{timeout:2500});
  expect(await page.evaluate(()=>new URL(performance.getEntriesByType('navigation')[0].name).pathname)).toBe('/files');
});

test('invalid legacy URLs cannot be opened in the sidebar or embedded', async ({page})=>{
  await fixture(page);
  await page.goto('/external/1');
  await expect(page.getByText('Workshop',{exact:true})).toBeVisible();
  await expect(page.getByText('Legacy entry',{exact:true})).toHaveCount(0,{timeout:1500});
  await expect(page.getByRole('main').locator('iframe')).toHaveCount(0);
});

test('phone drawer owns keyboard focus until dismissed',async ({page})=>{
  await page.setViewportSize({width:390,height:844});
  await fixture(page);
  await page.goto('/files');
  const menu=page.getByRole('button',{name:'Open menu'});
  await menu.click();
  const inside = ()=> page.evaluate(()=>!!document.activeElement?.closest('#sidebar-navigation'));
  await expect.poll(inside,{timeout:1500}).toBe(true);
  for(let i=0;i<18;i++){
    await page.keyboard.press('Tab');
    expect(await inside()).toBe(true);
  }
  await page.keyboard.press('Escape');
  await expect(menu).toBeFocused();
});

test('change password disables submissions until all requirements are met',async ({page})=>{
  await fixture(page);
  await page.goto('/files');
  await page.getByTitle('Change Password',{exact:true}).click();
  const form=page.getByRole('dialog',{name:'Change Password'});
  await form.getByLabel('Current Password',{exact:true}).fill('fixture');
  for(const password of ['Ab1!cd','abcdefgh','Long-Password1']){
    await form.getByLabel('New Password',{exact:true}).fill(password);
    await form.getByLabel('Confirm New Password',{exact:true}).fill(password);
    const submit = form.locator('[type="submit"]');
    if (password === 'Long-Password1') await expect(submit).toBeEnabled();
    else await expect(submit).toBeDisabled({timeout:1200});
  }
});

test('privacy mode still renders sign-in without web storage',async({page})=>{
  await fixture(page,[],false);
  await page.addInitScript(()=>{
    for(const key of ['localStorage','sessionStorage']){
      Object.defineProperty(window,key,{get(){throw new DOMException('storage denied','SecurityError')}});
    }
  });
  await page.goto('/login');
  await expect(page.getByRole('button',{name:'Sign in',exact:true})).toBeVisible({timeout:3000});
});

test('the first login render waits for the appliance language',async({page})=>{
  await fixture(page,[],false);
  const loaded=Promise.withResolvers<void>();
  const started=Promise.withResolvers<void>();
  await page.route('**/system/appliance',async route=>{
    started.resolve();
    await loaded.promise;
    await route.fulfill({json:{locale:'de'}});
  });
  await page.goto('/login',{waitUntil:'domcontentloaded'});
  try {
    await started.promise;
    await page.evaluate(()=>new Promise<void>(resolve=>requestAnimationFrame(()=>requestAnimationFrame(()=>resolve()))));
    await expect(page.getByRole('button',{name:'Sign in',exact:true})).toHaveCount(0,{timeout:500});
  } finally { loaded.resolve() }
  await expect(page.locator('html')).toHaveAttribute('lang','de');
});

for (const readOnly of [true,false]) {
  test(readOnly?'read only kiosk cannot change system or plug power':'kiosk sends the confirmed power state even if the device changes',async({page})=>{
    const {actions}=await fixture(page, readOnly?['inventory:read']:['inventory:read','inventory:update','smart_plugs:control']);
    await page.goto('/spoolbuddy');
    await page.getByRole('button',{name:'Open quick menu'}).click();
    const plug=page.getByRole('button',{name:/Example printer.*OFF/i});
    if(readOnly){
      await expect(plug).toBeDisabled({timeout:2000});
      await expect(page.getByRole('button',{name:'Reboot'})).toBeDisabled();
      return;
    }
    await plug.click();
    await page.getByRole('dialog').getByRole('button',{name:'Turn On',exact:true}).click();
    await expect.poll(()=>actions,{timeout:2000}).toEqual(['on']);
  });
}

for(const action of ['sign in','verify','send email'] as const){
  test('pending '+action+' cannot change the confirmed login choice',async({page})=>{
    await fixture(page,[],false);
    const received = Promise.withResolvers<void>();
    const finish = Promise.withResolvers<void>();
    const block=async()=>{received.resolve();await finish.promise};
    await page.route('**/auth/login', async route=>{
      if(action==='sign in') await block();
      await route.fulfill({json:{requires_2fa:true,pre_auth_token:'first',two_fa_methods:['totp','email']}});
    });
    await page.route('**/auth/2fa/verify',async route=>{
      if(action==='verify') await block();
      await route.fulfill({json:{access_token:'second-session',user:{id:5,username:'operator',groups:[],permissions:[]}}});
    });
    await page.route('**/auth/2fa/email/send',async route=>{
      await block();
      await route.fulfill({json:{message:'Sent',pre_auth_token:'resend'}});
    });
    await page.goto('/login');
    await page.getByLabel('Username',{exact:true}).fill('user');
    await page.getByLabel('Password',{exact:true}).fill('fixture');
    await page.getByRole('button',{name:'Sign in',exact:true}).click();
    try{
      if(action==='sign in'){
        await received.promise;
        const choice=page.locator('#remember-me');
        if(await choice.isEnabled()) await choice.check();
        finish.resolve();
      }
      if(action==='send email'){
        await page.getByRole('button',{name:'Email Code',exact:true}).click();
        await page.getByRole('button',{name:'Send Code via Email'}).click();
      }else{
        await page.getByPlaceholder('000000').fill('123456');
        await page.getByRole('button',{name:'Verify',exact:true}).click();
      }
      if(action==='sign in'){
        await expect(page).toHaveURL(/\/$/);
        expect(await page.evaluate(()=>localStorage.getItem('auth_token'))).toBeNull();
      }else{
        await received.promise;
        await expect(page.getByRole('button',{name:/Back to login/})).toBeDisabled({timeout:1500});
      }
    }finally{finish.resolve()}
  });
}
