'use strict';

// Static, same-origin client. Never persist the token or use HTML from the server.
(() => {
  const $ = id => document.getElementById(id);
  const sections = {overview:'overview', storage:'storage', files:'web_files', trash:'web_trash', containers:'containers',members:'web_members',sharing:'web_sharing'};
  const localeMenu = document.createElement('select');
  const state = {
    pool:'', session:null, token:'', language:'en', labels:{}, generation:0, revision:0, page:'overview',
    folder:'', busy:false, active:false, recover:false, requests:new Set()
  };
  function t(key, ...values) {
    const text = state.labels[state.language]?.[key] ?? state.labels.en?.[key] ?? key;
    return text.replace(/\{(\d+)\}/g, (_, i) => values[i] ?? '');
  }
  function el(tag, cls, ...children) {
    const node = document.createElement(tag);
    if (cls) node.className = cls;
    node.append(...children);
    return node;
  }
  function vector(name, attrs) {
    const shape = document.createElementNS('http://www.w3.org/2000/svg', name);
    for (const [key,value] of Object.entries(attrs)) shape.setAttribute(key,value);
    return shape;
  }
  function icon(key) {
    const svg = vector('svg', {'aria-hidden':'true'});
    svg.append(vector('use',{href:'#ico-'+key}));
    return svg;
  }
  function button(label, action, cls='', symbol='') {
    const b = el('button',cls);
    b.type = 'button';
    if (symbol) b.append(icon(symbol));
    b.append(label);
    b.addEventListener('click',action);
    return b;
  }
  const card = (...children) => el('section','card',...children);
  const line = (...children) => el('div','line',...children);
  const text = value => el('small','',value);
  const title = value => el('h2','',value);
  const strong = value => el('strong','',value);
  const empty = message => el('p','empty',message);
  const badge = (label, style='') => el('span','badge '+style,label);
  const fact = (label, value) => el('div','fact',text(label),strong(value));
  const format = (n, precision=1) => Number(n).toLocaleString(state.language,{maximumFractionDigits:precision});
  function bytes(n) {
    if (!Number.isFinite(n)) return '—';
    const units = ['B','KiB','MiB','GiB','TiB','PiB'];
    let i=0;
    while(n>=1024 && i<units.length-1){ n/=1024; i++; }
    return format(n,n<10?2:1)+' '+units[i];
  }
  const rate = n => bytes(n)+'/s';
  const stamp = n => new Date(n*1000).toLocaleString(state.language);
  function flash(message='', error=false) {
    $('feedback').textContent = message;
    $('feedback').hidden = !message;
    $('feedback').classList.toggle('error',error);
  }
  const errors = {
    invalid_path_or_input:'web_invalid', missing:'web_invalid', access_denied:'forbidden',
    already_exists:'web_conflict', reserved_space:'web_reserved', write_busy:'web_busy',
    limit_exceeded:'web_limit', 'auto-remove container':'action_autoremove',
    'another action is running':'action_busy', 'not found':'action_missing',
    'docker failed':'action_unknown', filesystem_error:'web_web_error', stale_revision:'refresh'
  };
  async function request(path, method='GET', data, binary=false, selected=state.pool) {
    const controller = new AbortController();
    state.requests.add(controller);
    const headers = {Authorization:'Bearer '+state.token};
    if (selected && (path.startsWith('api/files') || path.startsWith('api/storage'))) {
      headers['X-RBay-Pool']=selected;
    }
    let body;
    if (data instanceof File) {
      body=data;
      headers['Content-Type']='application/octet-stream';
    } else if (data!==undefined){
      body=JSON.stringify(data);
      headers['Content-Type']='application/json';
    }
    const timeout = setTimeout(()=>controller.abort(),binary || body instanceof File ? 1800000 : 40000);
    try{
      const res=await fetch('../'+path,{method,headers,body,cache:'no-store',redirect:'error',
        mode:'same-origin',credentials:'omit',signal:controller.signal});
      if (res.status===401){
        logout(t('invalid_token'));
        throw new Error(t('invalid_token'));
      }
      if(!res.ok){
        const error=await res.json().catch(()=>({}));
        throw new Error(t(errors[error.error] || 'http_status',res.status));
      }
      if (binary) return await res.blob();
      if (res.status===204 || res.status===201) return null;
      return await res.json();
    } catch(err) {
      if (method!=='GET' && (err.name==='AbortError' || err instanceof TypeError)) {
        throw new Error(t('action_unknown'));
      }
      if (err.name==='AbortError') throw new Error(t('timeout'));
      if (err instanceof TypeError) throw new Error(t('unreachable'));
      throw err;
    } finally {
      clearTimeout(timeout);
      state.requests.delete(controller);
    }
  }
  function logout(message='') {
    state.generation++; state.revision++;
    for(const req of state.requests) req.abort();
    clearTimeout(state.expiry);
    state.active=false; state.token=''; state.busy=false; state.folder=''; state.recover=false;
    state.session=null; state.pool=''; $('release').textContent='';
    $('nav').replaceChildren();
    if ($('prompt').open) $('prompt').close();
    if ($('invitation').open) $('invitation').close();
    $('issued').value='';
    $('token').value=''; $('name').value=''; $('picker').value=''; $('picker').onchange=null;
    $('host').textContent=''; $('page').replaceChildren();
    $('updated').textContent=''; $('context').textContent=''; $('question').textContent='';
    $('app').hidden=true; $('gate').hidden=false;
    $('login-error').textContent=message; $('choose').append(localeMenu);
    flash(); $('token').focus();
  }
  // The server remains the authority, including on requests from an old tab.
  function allowed(page) {
    if (!Object.hasOwn(sections,page) || !state.session) return false;
    if (!state.session.admin) return page==='files'||page==='trash';
    return state.session.site || (page!=='members' && page!=='sharing');
  }
  function navigation() {
    $('nav').replaceChildren();
    for (const [section,label] of Object.entries(sections)) {
      if (!allowed(section)) continue;
      const nav=button(t(label),()=>navigate(section),'',section);
      nav.dataset.page=section;
      $('nav').append(nav);
    }
  }
  function setSession(session) {
    state.session=session;
    $('release').textContent='v'+session.version;
    if (!session.pools.some(pool=>pool.id===state.pool)) {
      state.pool=(session.pools.find(p=>p.workspace.writable)??session.pools[0])?.id??'';
      state.folder='';
    }
  }
  function currentPool() {
    return state.session.pools.find(pool=>pool.id===state.pool);
  }
  function choosePool(id,page) {
    if (state.busy || $('prompt').open) return;
    state.pool=id;
    state.folder='';
    navigate(page);
  }
  function poolMenu(pools,selected,withPaths=false) {
    const select=el('select');
    select.setAttribute('aria-label',t('storage_pool'));
    for (const p of pools) {
      select.add(new Option(p.name+(withPaths?' / '+p.shared:''),p.id));
    }
    if (pools.some(p=>p.id===selected)) select.value=selected;
    return select;
  }
  function poolPicker(page) {
    const current=currentPool(), pick=poolMenu(state.session.pools,state.pool);
    pick.id='pool';
    pick.onchange=()=>{
      if (state.busy) {pick.value=state.pool;return;}
      choosePool(pick.value,page);
    };
    const ws=current.workspace;
    return el('section','card poolbar',line(icon('storage'),text(t('storage_pool')),pick),
      line(badge(t(ws.writable?'web_writable':'web_readonly')),text(t('web_spare')+' '+bytes(ws.available))));
  }
  function poolCards() {
    const group=el('div','twocol');
    for (const pool of state.session.pools) {
      const ws=pool.workspace;
      const view=card(capacity(pool.name,ws,ws.policy.warnPercent),el('hr'),
        line(text([pool.filesystem,pool.mount?t('web_mount'):t('web_folder')].filter(Boolean).join(' · ')),
          badge(t(ws.writable?'web_writable':'web_readonly'))),
        line(button(t('web_files'),()=>choosePool(pool.id,'files'),'flat','files'),
             button(t('web_policy'),()=>choosePool(pool.id,'storage'),'flat','storage')));
      if (pool.id===state.pool) view.classList.add('selected');
      group.append(view);
    }
    return group;
  }

  function permissionMenu(pool,value='read',none=false) {
    const field=el('select');
    field.setAttribute('aria-label',t('web_permission'));
    if (none) field.add(new Option(t('web_no_access'),'none'));
    field.add(new Option(t('web_readonly'),'read'));
    if (pool.workspace.writable) field.add(new Option(t('web_writable'),'write'));
    field.value=value==='write'&&!pool.workspace.writable?'read':value;
    return field;
  }
  function nameField(placeholder) {
    const input=el('input');
    input.required=true;
    input.maxLength=32;
    input.autocomplete='off';
    input.spellcheck=false;
    input.placeholder=placeholder;
    input.autocapitalize='off';
    return input;
  }
  function downloadConfig(name,value) {
    const a=el('a');
    a.download=name;
    a.href=URL.createObjectURL(new Blob([value],{type:'text/plain;charset=utf-8'}));
    a.click();
    setTimeout(()=>URL.revokeObjectURL(a.href),30000);
  }
  function showInvitation(token) {
    const modal=$('invitation');
    $('issued').value=token;
    modal.onclose=()=>{$('issued').value='';};
    modal.oncancel=modal.onclose;
    $('dismiss').onclick=()=>{$('issued').value='';modal.close();};
    modal.showModal();
    $('issued').select();
  }
  async function changeAccess(model,edit,subtitle) {
    if (!await ask(t(edit.action==='revoke'?'web_revoke':'web_save'),subtitle,
                   t(edit.action==='revoke'?'remove':'web_save'))) return;
    const generation=state.generation;
    flash();
    await mutation(async()=>{
      const response=await request('api/admin/access','POST',{revision:model.revision,edit});
      if (response.token && generation===state.generation) showInvitation(response.token);
    });
  }
  function accessForm(model,protocol) {
    const sharing=!!protocol;
    const pools=state.session.pools.filter(p=>!sharing||p.shared);
    if (!pools.length) return empty(t('web_no_export'));
    const pool=poolMenu(pools,state.pool,sharing);
    const selected=()=>pools.find(p=>p.id===pool.value);
    const identity=nameField(protocol==='nfs'?'192.168.1.25':'alex');
    if(protocol!=='nfs') identity.pattern='[a-z][a-z0-9_\\-]{0,31}';
    const label=sharing?(protocol==='smb'?'web_smb_user':'web_nfs_host'):'web_username';
    const row=el('form','policy',el('label','',t(label),identity),el('label','',t('storage_pool'),pool));
    const rights=el('label','',t('web_permission'));
    let mode;
    const reset=()=>{
      mode=permissionMenu(selected());
      rights.replaceChildren(t('web_permission'),mode);
    };
    reset();
    pool.onchange=reset;
    row.append(rights,el('button','primary',t(sharing?'web_save':'web_invite')));
    row.onsubmit=event=>{
      event.preventDefault();
      const subject=identity.value.trim();
      const edit=sharing?{action:'share',protocol,subject}:{action:'invite',name:subject};
      edit.pool=pool.value;
      edit.access=mode.value;
      changeAccess(model,edit,[protocol?.toUpperCase(),subject,pool.selectedOptions[0].text,mode.selectedOptions[0].text].filter(Boolean).join(' · '));
    };
    return row;
  }
  function members(model) {
    const cards=[card(line(title(t('web_members')),badge(String(model.members.length))),
                      text(t('web_member_note')),accessForm(model,null))];
    for (const member of model.members) {
      const block=card(line(title(member.name),button(t('web_revoke'),
        ()=>changeAccess(model,{action:'revoke',name:member.name},member.name),'danger')));
      block.dataset.member=member.name;
      for(const p of state.session.pools) {
        const mode=permissionMenu(p,(Object.hasOwn(member.grants,p.id)?member.grants[p.id]:null)??'none',true);
        mode.setAttribute('aria-label',p.name);
        const save=button(t('web_save'),()=>{
          changeAccess(model,{action:'grant',pool:p.id,name:member.name,access:mode.value},
            [member.name,p.name,mode.selectedOptions[0].text].join(' · '));
        });
        save.disabled=true;
        mode.onchange=()=>{save.disabled=false;};
        block.append(el('div','grant',strong(p.name),mode,save));
      }
      cards.push(block);
    }
    return cards;
  }
  function sharing(model) {
    const cards=[card(title(t('web_sharing')),el('p','notice',t('web_share_note')))];
    for (const protocol of ['smb','nfs']) {
      const file=protocol==='smb'?'rbay.conf':'rbay.exports';
      const rules=model.shares.filter(r=>r.protocol===protocol);
      const block=card(line(title(protocol.toUpperCase()),badge(String(rules.length))),accessForm(model,protocol));
      block.dataset.protocol=protocol;
      for (const rule of rules) {
        const p=state.session.pools.find(p=>p.id===rule.pool);
        const access=rule.access==='write'&&p.workspace.writable?'web_writable':'web_readonly';
        const label=p.name+' / '+p.shared;
        block.append(el('div','grant',el('div','details',strong(rule.subject),text(label)),badge(t(access)),
          button(t('remove'),()=>changeAccess(model,{action:'share',...rule,access:'none'},
            [t('remove'),protocol.toUpperCase(),rule.subject,label].join(' · ')),'danger')));
      }
      const body=model.preview[protocol];
      const preview=el('details','config',el('summary','',t('web_preview')+' · '+file),
        el('pre','',body||t('web_empty')),button(t('download'),()=>downloadConfig(file,body),'','file'));
      block.append(preview);
      cards.push(block);
    }
    return cards;
  }

  function applyLanguage() {
    document.documentElement.lang=state.language;
    document.title='RBay · '+t('web_console');
    document.querySelectorAll('[data-t]').forEach(n=>{n.textContent=t(n.dataset.t)});
    $('logout').setAttribute('aria-label',t('web_logout'));
    localeMenu.setAttribute('aria-label',t('language'));
    navigation();
    $('login-error').textContent='';
    if(state.active) navigate(state.page);
  }
  $('login').addEventListener('submit',async event=>{
    event.preventDefault();
    if($('connect').disabled) return;
    $('connect').disabled=true;
    $('login-error').textContent='';
    const generation=++state.generation;
    state.token=$('token').value; $('token').value='';
    try{
      const identity=await request('api/session');
      if(generation!==state.generation) return;
      setSession(identity);
      navigation();
      state.active=true; $('settings').append(localeMenu);
      $('gate').hidden=true; $('app').hidden=false;
      const wanted=location.hash.slice(1);
      navigate(allowed(wanted)?wanted:identity.admin?'overview':'files');
    } catch(e){ if(generation===state.generation) logout(e.message); }
    finally { $('connect').disabled=false; }
  });
  $('logout').onclick=()=>logout();
  $('refresh').onclick=()=>{if(!state.busy) refresh()};
  window.addEventListener('pagehide',()=>logout());

  function navigate(page){
    if(!allowed(page) || state.busy || $('prompt').open) return;
    state.page=page;
    $('nav').querySelectorAll('button').forEach(n=>{
      if(n.dataset.page===page) n.setAttribute('aria-current','page');
      else n.removeAttribute('aria-current');
    });
    $('title').textContent=t(sections[page]);
    $('page').replaceChildren(text(t('reading')));
    flash(); refresh();
  }
  async function refresh(quiet=false) {
    if (!state.active || state.busy) return;
    const revision=++state.revision, page=state.page;
    clearTimeout(state.expiry);
    try{
      if (state.session.site) {
        const session=await request('api/session');
        if (revision!==state.revision) return;
        setSession(session);
      }
      const {admin,site,name}=state.session;
      let content,live,fresh=true;
      if (admin && !['members','sharing'].includes(page)) {
        live=await request('metrics/live');
        if (revision!==state.revision) return;
        fresh=Math.abs(Date.now()/1000-live.sample.t)<=15;
      }
      if (page==='sharing'||page==='members') {
        const info=await request('api/admin/access');
        if (revision!==state.revision) return;
        content=page==='members'?members(info):sharing(info);
      } else if (page==='containers') {
        content=containers(live,fresh);
      } else if (page==='files'||page==='trash') {
        const workspace=site?currentPool()?.workspace:(await request('api/storage')).workspace;
        if (revision!==state.revision) return;
        content=site&&!workspace?[card(empty(t('web_no_access')))]:await files(workspace,page==='trash');
        if (revision!==state.revision) return;
        if (site&&workspace) content.unshift(poolPicker(page));
      } else {
        const storage=await request('api/storage');
        if (revision!==state.revision) return;
        content=page==='overview'?overview(live,storage,await request('metrics/history?range=300')):volumes(storage);
        if (revision!==state.revision) return;
        if (site && page==='storage') content.unshift(poolCards(),poolPicker(page));
      }
      if (revision!==state.revision || state.busy) return;
      $('host').textContent=live?.info.host??(admin?$('host').textContent||name:name);
      $('led').classList.toggle('offline',!fresh);
      $('updated').textContent=fresh?t('last_update',new Date(live?live.sample.t*1000:Date.now()).toLocaleTimeString(state.language)):t('stale_live');
      $('page').replaceChildren(...content);
      if (!quiet || state.recover) flash();
      state.recover=false;
      if(page==='containers' && fresh && live?.info.manage?.includes('containers')){
        state.expiry=setTimeout(()=>{
          if(revision!==state.revision||!state.active) return;
          $('page').querySelectorAll('.actions button').forEach(b=>b.disabled=true);
          flash(t('action_stale'),true);
        }, Math.max(0,live.sample.t*1000+15000-Date.now()));
      }
    } catch(e){
      if (revision!==state.revision) return;
      state.recover=true;
      $('led').classList.add('offline');
      $('updated').textContent=t('connection_issue');
      flash(e.message,true);
      if (page==='members'||page==='sharing'||!state.session?.admin) $('page').replaceChildren();
      if (page==='containers') $('page').replaceChildren(empty(t('action_stale')));
      if (page==='files' && state.folder) {
        $('page').replaceChildren(card(button(t('web_root'),()=>{
          state.folder=''; navigate('files');
        },'flat','files')));
      }
    }
  }
  // Leave forms, focus and selected rows alone during background updates.
  setInterval(()=>{
    if (state.active && state.page==='overview' && !document.hidden && !state.busy && !$('prompt').open && !state.polling) {
      state.polling=true;
      refresh(true).finally(()=>{state.polling=false;});
    }
  },5000);

  function metric(label,value,points) {
    const item=el('div','metric',el('h3','',label),strong(value));
    const svg=vector('svg',{class:'plot',viewBox:'0 0 200 64',preserveAspectRatio:'none','aria-hidden':'true'});
    const series=points.slice(-180).filter(Number.isFinite);
    if(series.length<2) {
      item.append(el('div','placeholder muted',series.length?t('waiting_sample'):'—'));
      return item;
    }
    const max=Math.max(1,...series)*1.08;
    svg.append(vector('polyline',{points:series.map((v,i)=>(200*i/(series.length-1))+','+(62-60*v/max)).join(' ')}));
    item.append(svg);
    return item;
  }
  function capacity(name,space,threshold=85){
    if(!space || !space.total) return empty(t('no_capacity'));
    const pct=100*space.used/Math.max(1,space.used+space.available);
    const meter=el('progress');meter.max=100;meter.value=pct;
    meter.setAttribute('aria-label',name);
    return el('div','',line(strong(name),badge(format(pct)+'%',pct>=threshold?'warn':'')),
      meter,line(text(t('used',bytes(space.used))),text(t('web_spare')+' '+bytes(space.available))));
  }
  function overview({info,sample:s},storage,h){
    const logo=el('img');logo.src='device.svg';logo.alt='';
    const hours=Math.floor(info.uptime/3600);
    const uptime=hours>=24?t('uptime_days',Math.floor(hours/24),hours%24):t('uptime_hours',hours,Math.floor(info.uptime/60)%60);
    const hero=el('div','hero',logo,el('div','',title(info.host),text(t('host_summary',info.kernel,info.cores))),
      el('div','facts',fact(t('uptime'),uptime),fact(t('load_minute'),format(info.load[0],2)),fact(t('running_total'),info.containers.length?info.containers.filter(r=>r.state==='running').length+' / '+info.containers.length:'—')));
    const metrics=el('div','grid',
      metric(t('cpu'),format(s.cpu)+'%',h.cpu),
      metric(t('memory'),s.memTotal?format(s.mem*100/s.memTotal)+'%':'—',h.mem),
      metric(t('cpu_temp'),s.temp==null?'—':format(s.temp)+' °C',h.temp),
      metric(t('disk_io'),rate(s.rd+s.wr),h.rd.map((n,i)=>n+h.wr[i])));
    const usage=card(line(title(t('storage')),button(t('view_details'),()=>navigate('storage'),'flat')),
      capacity(t('system_volume'),storage.root));
    if (state.session.site) {
      for(const p of state.session.pools) usage.append(el('hr'),capacity(p.name,p.workspace,p.workspace.policy.warnPercent));
    } else if (storage.workspace) usage.append(el('hr'),capacity(t('web_zone'),storage.workspace,storage.workspace.policy.warnPercent));
    const network=card(title(t('net_speed')),el('div','stack',
       line(text(t('download')),strong(rate(s.rx))),line(text(t('upload')),strong(rate(s.tx))),
       line(text(t('read')),strong(rate(s.rd))),line(text(t('write')),strong(rate(s.wr)))));
    return [hero,metrics,el('div','twocol',usage,network)];
  }

  async function mutation(work,success=t('web_done')){
    if (state.busy || !state.active) return;
    const generation=state.generation;
    state.busy=true;state.revision++;localeMenu.disabled=true;
    $('refresh').disabled=true;
    try {
      const result=await work();
      if (generation!==state.generation) return;
      state.busy=false;
      await refresh(true);
      if (generation===state.generation && !$('feedback').classList.contains('error')) flash(result||success);
    }catch(e){
      if (generation!==state.generation) return;
      if (['members','sharing','containers'].includes(state.page)) {
        state.busy=false;
        await refresh(true);
      }
      if (generation===state.generation) flash(e.message,true);
    }finally{
      if(generation===state.generation) state.busy=false;
      localeMenu.disabled=false; $('refresh').disabled=false;
    }
  }

  function volumes(s) {
    const out=[],ws=s.workspace, pool=state.pool;
    if (ws){
      const form=el('form','policy');
      const number=(key,value,min,max)=>{
        const field=el('input');field.type='number';field.required=true;
        field.min=min;field.max=max;field.value=value;field.disabled=!ws.writable;
        form.append(el('label','',t(key),field));return field;
      };
      const warning=number('web_threshold',ws.policy.warnPercent,1,99);
      const reserve=number('web_reserve',ws.policy.reserveMib,0,1073741824);
      if(ws.writable) form.append(el('button','primary',t('web_save')));
      form.onsubmit=event=>{
        event.preventDefault();
        const values={warnPercent:warning.valueAsNumber,reserveMib:reserve.valueAsNumber};
        flash();
        mutation(async()=>{await request('api/storage/policy','PUT',values,false,pool)});
      };
      const block=card(line(title(t('web_policy')),badge(t(ws.writable?'web_writable':'web_readonly'))),
        capacity(currentPool()?.name??t('web_zone'),ws,ws.policy.warnPercent),form);
      if (ws.warning) block.append(el('p','hint warn',t('attention')+' · '+t('web_threshold')+' '+ws.policy.warnPercent));
      out.push(block);
    }
    const volumes=s.volumes.length?s.volumes:[{...s.root,mount:'/',filesystem:'—'}];
    out.push(el('div','twocol',...volumes.map(v=>card(capacity(v.mount,v),el('hr'),
        line(text(t('web_filesystem')),strong(v.filesystem)),line(text(t('web_capacity')),strong(bytes(v.total)))))));
    out.push(text(t('separate_volumes')));
    return out;
  }

  function ask(question,context,action,initial=null){
    if(state.busy || $('prompt').open || !state.active) return Promise.resolve(null);
    $('question').textContent=question; $('context').textContent=context;
    $('apply').textContent=action;
    const input=$('name');
    input.value=initial??''; input.hidden=initial===null; input.required=!input.hidden;
    input.setAttribute('aria-label',t('web_file_name'));
    return new Promise(resolve=>{
      const dialog=$('prompt');
      dialog.returnValue='';
      dialog.onclose=()=>resolve(dialog.returnValue==='ok'?(initial===null?true:input.value):null);
      $('cancel').onclick=()=>dialog.close();
      $('confirm').onsubmit=event=>{event.preventDefault();dialog.close('ok');};
      dialog.showModal();
      if(initial===null) $('cancel').focus(); else input.select();
    });
  }

  const join=(folder,name)=>folder?folder+'/'+name:name;
  const locationOf=path=>new URLSearchParams({path}).toString();
  async function files(ws,bin){
    if(!ws) return [card(empty(t('web_disabled')))];
    const path=state.folder, pool=state.pool;
    const scoped=(url,method,data,binary)=>request(url,method,data,binary,pool);
    const list=bin?await scoped('api/files/trash'):(await scoped('api/files?'+locationOf(path))).entries;
    const search=el('input');search.type='search';search.placeholder=t('web_search');
    search.setAttribute('aria-label',search.placeholder);
    const tools=el('div','tools',search,badge(t(ws.writable?'web_writable':'web_readonly')));
    const top=card(tools);
    const jump=part=>{if(state.busy)return;state.folder=part;navigate('files');};
    if(!bin){
      const crumbs=el('div','crumbs',button(t('web_root'),()=>jump(''),'flat'));
      let prefix='';
      for(const part of path.split('/').filter(Boolean)){
        prefix=join(prefix,part);
        const target=prefix;
        crumbs.append(text('/'),button(part,()=>jump(target),'flat'));
      }
      top.append(crumbs);
      if(ws.writable){
        tools.append(button(t('web_create'),async()=>{
          const name=await ask(t('web_create'),'/'+path,t('web_create'),'');
          if (!name) return;
          if(!validName(name)) return flash(t('web_invalid'),true);
          flash(); mutation(async()=>{await scoped('api/files/folder','POST',{path:join(path,name)})});
        },'','plus'),button(t('web_upload'),()=>{if(!state.busy)$('picker').click()},'primary','upload'));
        function upload(file){
          if(!file || state.busy || state.page!=='files'||path!==state.folder || state.pool!==pool)return;
          if(!validName(file.name))return flash(t('web_invalid'),true);
          if(file.size>ws.maxUpload)return flash(t('web_limit'),true);
          flash(t('web_uploading')+' '+file.name);
          mutation(async()=>{await scoped('api/files/upload?'+locationOf(join(path,file.name)),'POST',file);});
        }
        top.ondragover=e=>e.preventDefault();
        top.ondrop=e=>{e.preventDefault();upload(e.dataTransfer.files[0]);};
        $('picker').onchange=()=>{const f=$('picker').files[0];$('picker').value='';upload(f);};
      }
    }
    const table=el('ul','entries');
    const validName=n=>n && !n.startsWith('.') && !/[\\/\x00-\x1f\x7f]/.test(n);
    const paint=()=>{
      table.replaceChildren();
      const pattern=search.value.toLocaleLowerCase();
      for(const item of list){
        const name=bin?item.path:item.name;
        if(!name.toLocaleLowerCase().includes(pattern))continue;
        const target=join(path,name);
        const primary=item.directory?button(name,()=>jump(target),'flat'):strong(name);
        const meta=bin?stamp(item.time):((item.directory?t('web_folder'):bytes(item.bytes))+' · '+stamp(item.modified));
        const controls=el('div','actions');
        if(bin && ws.writable) controls.append(button(t('web_restore'),async()=>{
          if(!await ask(t('web_restore'),name,t('web_restore')))return;
          flash(); mutation(async()=>{await scoped('api/files/restore','POST',{id:item.id})});
        }));
        if(!bin && !item.directory) controls.append(button(t('download'),async()=>{
          if(state.busy)return;
          flash(t('reading'));
          const generation=state.generation;
          try {
            const data=await scoped('api/files/download?'+locationOf(target),'GET',undefined,true);
            if(generation!==state.generation)return;
            const url=URL.createObjectURL(data);
            const a=el('a'); a.href=url; a.download=name; a.click();
            setTimeout(()=>URL.revokeObjectURL(url),30000); flash();
          }catch(e){if(generation===state.generation)flash(e.message,true)}
        }));
        if(!bin && ws.writable){
          controls.append(button(t('web_rename'),async()=>{
            const value=await ask(t('web_rename'),name,t('web_rename'),name);
            if(!value||value===name)return;
            if(!validName(value)) return flash(t('web_invalid'),true);
            flash();mutation(async()=>{await scoped('api/files/move','POST',{from:target,to:join(path,value)})});
          }),button(t('web_recycle'),async()=>{
            if(!await ask(t('web_recycle_confirm'),name,t('web_recycle')))return;
            flash();mutation(async()=>{await scoped('api/files/trash','POST',{path:target})});
          },'danger'));
        }
        table.append(el('li','entry',icon(item.directory?'files':'file'),el('div','details',primary,text(meta)),controls));
      }
      if(!table.children.length)table.append(empty(t('web_empty')));
    };
    search.oninput=paint;paint();
    return [top,card(line(title(t(bin?'web_trash':'web_files')),text(String(list.length))),table)];
  }

  function containers({info,sample},fresh){
    const canManage=info.manage?.includes('containers');
    const rows=el('ul','entries');
    const view=card(line(title('Docker'),badge(t(canManage?'web_writable':'web_readonly'))));
    if (!canManage) view.append(text(t('action_enable')));
    if (!fresh) view.append(el('p','hint warn',t('action_stale')));
    if (!info.containers.length)view.append(empty(t('no_containers')));
    const status={running:'running',exited:'docker_stopped',paused:'docker_paused',restarting:'docker_restarting',dead:'docker_dead',created:'docker_created',removing:'docker_removing'};
    for(const c of info.containers){
      const actions=el('div','actions');
      const verbs=c.state==='running'?['restart','stop']:['exited','created'].includes(c.state)?['start']:[];
      if(canManage && fresh && /^[a-f0-9]{64}$/.test(c.id)) for(const verb of verbs){
        const label=t('container_'+verb);
        actions.append(button(label,async()=>{
          const question=verb==='start'?label:t('confirm_'+verb,c.name);
          if(!await ask(question,c.name,label))return;
          if(Math.abs(Date.now()/1000-sample.t)>15)return flash(t('action_stale'),true);
          flash(t('action_running'));
          mutation(async()=>{
            const result=await request('api/containers/'+c.id+'/'+verb,'POST');
            if(result?.pending || !result?.container)return t('action_pending');
            return result.container.state===(verb==='stop'?'exited':'running')?t('action_done'):t('action_current',result.container.state);
          });
        },verb==='stop'?'danger':''));
      }
      rows.append(el('li','entry',icon('containers'),el('div','details',strong(c.name),text(c.image+' · '+c.status)),
        badge(Object.hasOwn(status,c.state)?t(status[c.state]):c.state,c.state==='running'?'yes':''), actions));
    }
    view.append(rows);
    return [view];
  }
  async function start(){
    const res=await fetch('locales.json',{cache:'no-store',mode:'same-origin',redirect:'error'});
    const {languages,labels}=await res.json();
    state.labels=labels;
    const tags=languages.map(l=>l[0]);
    const requested=new URLSearchParams(location.search).get('lang');
    for (const raw of [requested,...navigator.languages]){
      if(!raw) continue;
      const base=raw.split('-')[0].toLowerCase();
      const code=tags.includes(raw)?raw:base==='zh'?(/Hant|TW|HK|MO/i.test(raw)?'zh-Hant':'zh-Hans'):base==='pt'?'pt-BR':base;
      if(tags.includes(code)){state.language=code;break;}
    }
    for(const [tag,label] of languages)localeMenu.add(new Option(label,tag));
    localeMenu.value=state.language;
    localeMenu.onchange=()=>{state.language=localeMenu.value;applyLanguage();};
    $('choose').append(localeMenu);
    $('location').textContent=location.host;
    applyLanguage(); $('token').focus();
  }
  start().catch(()=>{$('login-error').textContent='RBay · locales.json';});
})();
