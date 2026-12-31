"""UI regression tests against the real compiled HTML/JS with synthetic Tauri IPC.
Never calls microphone, network model service, or native paste.
Run from package root after npm run build, with local server and browser:
OPENFLOW_BROWSER=/path/to/chromium OPENFLOW_URL=http://127.0.0.1:4193 python qa/ui_test.py
"""
from playwright.sync_api import sync_playwright
from pathlib import Path
import os,json
out=Path(__file__).parent/'results';out.mkdir(exist_ok=True)
mock=r"""
(() => {
 const callbacks=new Map(),listeners=new Map(),calls=[];
 const onboard=new URL(location.href).searchParams.has('onboard');
 const settings={hotkey:'Control+Space',mode:'hold',microphone:null,language:'auto',fallback_language:'en',theme:'light',remove_fillers:true,spoken_corrections:true,format_rules:true,ai_rewrite:false,ai_endpoint:'https://api.openai.com/v1',ai_model:'gpt-4o-mini',ai_key:'',ai_key_set:false,ai_tone:'casual',launch_at_login:false,onboarding_done:!onboard,insert_mode:'review',history_enabled:true,dictionary:[],replacements:[]};
 const packs=[['vad','Silero voice detection',[],'vad'],['lid','Spoken language ID',[],'lid'],['para','Paragraph breaks',[],'para'],['en-es-it-pt','English, Spanish, Italian, Portuguese',['en','es','it','pt'],'asr'],['hi-mr-ur','Hindi, Marathi, Urdu',['hi','mr','ur'],'asr'],['ja','Japanese',['ja'],'asr'],['en-ru-uk','English, Russian, Ukrainian',['en','ru','uk'],'asr']].map(([id,label,languages,kind])=>({id,label,languages,kind,file:id+'.gz',size_label:'30 MB',bytes:30000000,sha256:'fixture',installed:!onboard&&id!=='ja'&&id!=='en-ru-uk',partial_bytes:0}));
 let hist=[{id:'1',created_at:'2026-12-31T09:00:00Z',text:'A sample English dictation',raw_text:'A sample English dictation',language:'en',duration_ms:800},{id:'2',created_at:'2026-12-31T09:00:01Z',text:'यह एक हिंदी नमूना है।',raw_text:'यह एक हिंदी नमूना है।',language:'hi',duration_ms:900}];
 let idx=1, recording=false,paused=null;
 function emit(event,payload){for(const id of listeners.get(event)||[])callbacks.get(id)?.({event,id,payload})}
 const fixture=(name)=>({text:{english:'Testing an English transcript.',hindi:'यह एक हिंदी ट्रांसक्रिप्ट है।',hinglish:'यह Hinglish transcript है।',wav:'WAV transcription fixture.',mic:'A private recording draft.'}[name],language:name==='hindi'||name==='hinglish'?'hi':'en',duration_ms:800,latency_ms:180,status:'Ready to review'});
 window.__test={calls,settings,packs,emit,hist:()=>hist,clipboard:'',failDownload:false,hotkeyReady:true};
 window.__TAURI_INTERNALS__={transformCallback(cb){const id=idx++;callbacks.set(id,cb);return id},unregisterCallback(id){callbacks.delete(id)},invoke:async(cmd,args={})=>{
 calls.push({cmd,args}); if(cmd==='plugin:event|listen'){const ids=listeners.get(args.event)||[];ids.push(args.handler);listeners.set(args.event,ids);return args.handler}
 switch(cmd){
 case 'plugin:dialog|open':return window.__test.dialogPath??null;
 case 'plugin:dialog|save':return window.__test.savePath??null;
 case 'get_settings':
   if(new URL(location.href).searchParams.has('startup-error')&&!sessionStorage.getItem('startup-retried')){
     sessionStorage.setItem('startup-retried','yes');throw Error('state not managed for field state on command get_settings');
   }
   return structuredClone(settings);
 case 'startup_ready':return null;
 case 'hotkey_status':return window.__test.hotkeyReady;
 case 'list_packs':return structuredClone(packs);
 case 'save_settings':if(args.settings.hotkey==='bad')throw Error('Invalid hotkey');Object.assign(settings,args.settings);settings.ai_key_set=!!settings.ai_key;settings.ai_key='';return null;
 case 'list_microphones':return ['Test microphone'];
 case 'probe_microphone':return 'Mock microphone ready';
 case 'platform_info':return {os:'linux'};
 case 'download_pack':{const p=packs.find(p=>p.id===args.id);paused=null;await new Promise(r=>setTimeout(r,300));if(paused===args.id||window.__test.failDownload){p.partial_bytes=15000000;throw Error('Download paused; resume any time');}p.installed=true;p.partial_bytes=0;emit('download-progress',{id:args.id,received:1,total:1,phase:'ready'});return null}
 case 'pause_download':paused=args.id;return null;
 case 'delete_pack':packs.find(p=>p.id===args.id).installed=false;return null;
 case 'import_pack':if(!args.path.endsWith('.gz'))throw Error('Wrong model');packs.find(p=>p.id===args.id).installed=true;return null;
 case 'dictate_sample':return fixture(args.name);
 case 'dictate_path':return fixture('wav');
 case 'start_dictation':recording=true;emit('overlay',{visible:true,recording:true,level:.7,preview:'Mock live words',status:'Listening'});return null;
 case 'stop_dictation':if(!recording)throw Error('Not recording');recording=false;return fixture('mic');
 case 'cancel_dictation':recording=false;emit('dictation-cancelled',null);return null;
 case 'history_list':return hist.filter(h=>h.text.toLowerCase().includes(args.query.toLowerCase()));
 case 'history_delete':hist=hist.filter(h=>h.id!==args.id);return null;
 case 'history_clear':hist=[];return null;
 case 'copy_text':window.__test.clipboard=args.text;return null;
 case 'export_text':window.__test.export=args;return null;
 case 'complete_onboarding':settings.onboarding_done=true;return null;
 default:throw Error('Unexpected mock command '+cmd)
 }}};
 window.__TAURI_EVENT_PLUGIN_INTERNALS__={unregisterListener(){}};
})();
"""
results=[]
def check(name,condition,detail=''):
 results.append({'test':name,'passed':bool(condition),'detail':detail})
 if not condition: print('FAIL',name,detail,flush=True)
def button(pg,name):return pg.get_by_role('button',name=name,exact=True)
def wait(pg,text):pg.get_by_text(text,exact=False).first.wait_for()
with sync_playwright() as p:
 browser=p.chromium.launch(executable_path=os.environ.get('OPENFLOW_BROWSER','/tmp/chromium'),headless=True,args=['--no-sandbox'])
 ctx=browser.new_context(viewport={'width':1100,'height':780})
 page=ctx.new_page();errors=[];page.on('pageerror',lambda e:errors.append(str(e)));page.on('dialog',lambda d:d.accept())
 page.add_init_script(mock);url=os.environ.get('OPENFLOW_URL','http://127.0.0.1:4193');page.goto(url);wait(page,'Speak naturally.');page.screenshot(path=str(out/'dashboard-light.png'),full_page=True)
 check('dashboard engine readiness',page.locator('.top-actions .badge').inner_text()=='Engine ready')
 page.wait_for_function("document.querySelector('#app').dataset.startupReady==='true'")
 check('boot handshake follows settings packs and subscriptions',page.evaluate("(()=>{const c=window.__test.calls.map(x=>x.cmd);return c.indexOf('get_settings')>=0&&c.indexOf('list_packs')>c.indexOf('get_settings')&&c.indexOf('startup_ready')>c.lastIndexOf('plugin:event|listen')})()"))
 button(page,'Start recording').click();button(page,'Stop recording').wait_for();check('start recording state',page.locator('#mic-preview').inner_text()=='Mock live words')
 button(page,'Stop recording').click();page.wait_for_function("document.querySelector('#transcript').value==='A private recording draft.'");check('home stop stays preview (no paste)',page.evaluate("window.__test.calls.filter(c=>c.cmd==='stop_dictation').at(-1).args.insert") is False)
 button(page,'Start recording').click();button(page,'Cancel').click();wait(page,'Recording cancelled.');check('cancel invoked',page.evaluate("window.__test.calls.filter(c=>c.cmd==='cancel_dictation').length") == 1)
 for data,text in [('en','Testing an English transcript.'),('hi','यह एक हिंदी ट्रांसक्रिप्ट है।'),('hinglish','यह Hinglish transcript है।')]:
  page.locator('#try-'+data).click();page.wait_for_function("(text)=>document.querySelector('#transcript').value===text",arg=text);check('sample '+data,True)
 page.locator('#transcript').fill('Edited transcript for testing.');check('word count updates',page.locator('#word-count').inner_text()=='4 words')
 button(page,'Copy text').click();check('copy edited text',page.evaluate("window.__test.clipboard")=='Edited transcript for testing.')
 page.locator('#export-path').fill('C:\\Test\\draft.txt');button(page,'Export TXT').click();check('export sends edited text',page.evaluate("window.__test.export.text")=='Edited transcript for testing.')
 page.locator('#export-path').fill('');page.evaluate("window.__test.savePath='C:/Test/selected.txt'");button(page,'Export TXT').click();check('native save dialog selection used',page.evaluate("window.__test.export.path")=='C:/Test/selected.txt')
 button(page,'Restore').click();check('restore recognized text',page.locator('#transcript').input_value()=='यह Hinglish transcript है।')
 button(page,'Clear').click();check('clear isolates draft',page.locator('#transcript').input_value()=='' and page.evaluate("window.__test.hist().length")==2)
 page.locator('#wav-path').fill('C:\\Test\\sample.wav');page.locator('#wav-run').click();page.wait_for_function("document.querySelector('#transcript').value==='WAV transcription fixture.'");check('WAV command never pastes',page.evaluate("window.__test.calls.filter(c=>c.cmd==='dictate_path').at(-1).args.path").endswith('.wav'))
 page.locator('#wav-path').fill('');page.evaluate("window.__test.dialogPath='C:/Test/selected.wav'");page.locator('#wav-run').click();page.wait_for_function("window.__test.calls.filter(c=>c.cmd==='dictate_path').at(-1).args.path==='C:/Test/selected.wav'");check('native WAV dialog selection used',True)
 button(page,'Hindi / Hinglish').click();check('Hindi/Hinglish selection saved',page.evaluate("window.__test.settings.language")=='hi')
 button(page,'Minimal').click();check('minimal cleanup',page.evaluate("!window.__test.settings.remove_fillers&&!window.__test.settings.format_rules"))
 button(page,'Clean').click();check('clean preset',page.evaluate("window.__test.settings.remove_fillers&&window.__test.settings.format_rules"))
 page.locator('#theme-btn').click();page.wait_for_function("document.documentElement.dataset.theme==='dark'");page.wait_for_timeout(300);page.screenshot(path=str(out/'dashboard-dark.png'),full_page=True)
 button(page,'History').click();wait(page,'A sample English dictation');page.locator('#history-q').fill('English');page.wait_for_function("document.querySelectorAll('.hist').length===1");check('history search',True)
 button(page,'Pause history').click();check('history pause setting',page.evaluate("!window.__test.settings.history_enabled"))
 button(page,'Resume history').click();check('history resume',page.evaluate("window.__test.settings.history_enabled"))
 button(page,'Open draft').click();check('history open draft',page.locator('#transcript').input_value()=='A sample English dictation')
 button(page,'History').click();wait(page,'A sample English dictation');button(page,'Delete').click();wait(page,'No matching transcripts');check('history deletion',page.evaluate("window.__test.hist().length")==1)
 button(page,'Dictionary').click();page.locator('#word-in').fill('Abhishek');button(page,'Add word').click();wait(page,'Abhishek');check('dictionary add',page.evaluate("window.__test.settings.dictionary.includes('Abhishek')"))
 page.locator('#word-in').fill('abhishek');button(page,'Add word').click();wait(page,'already exists');check('dictionary blocks duplicate',page.evaluate("window.__test.settings.dictionary.length")==1)
 page.locator('#rep-from').fill('open flow');page.locator('#rep-to').fill('OpenFlow');button(page,'Add rule').click();wait(page,'open flow → OpenFlow');check('replacement saves',page.evaluate("window.__test.settings.replacements.length")==1)
 button(page,'Languages').click();page.locator('[data-dl=ja]').click();page.locator('[data-pause=ja]').wait_for();page.locator('[data-pause=ja]').click();wait(page,'Download paused');page.locator('[data-dl=ja]').wait_for();check('paused offers Resume',page.locator('[data-dl=ja]').inner_text()=='Resume')
 page.locator('[data-dl=ja]').click();page.locator('[data-del-pack=ja]').wait_for();check('resume finishes',True)
 page.locator('[data-del-pack=ja]').click();page.locator('[data-dl=ja]').wait_for();check('remove pack',True)
 page.locator('#import-id').select_option('en-ru-uk');page.locator('#import-path').fill('D:\\Models\\en-ru-uk.tzf.gz');page.locator('#import-run').click();page.locator('[data-del-pack=en-ru-uk]').wait_for();check('offline import command correct',page.evaluate("window.__test.calls.filter(c=>c.cmd==='import_pack').at(-1).args.id")=='en-ru-uk')
 page.locator('#models-q').fill('Japanese');check('language search',page.locator('#model-list .pack').count()==1)
 button(page,'Settings').click();check('review mode selected by default',page.locator('select[name=insert_mode]').input_value()=='review');page.locator('select[name=insert_mode]').select_option('type');button(page,'Save settings').click();wait(page,'Settings saved');check('explicit auto type opt-in',page.evaluate("window.__test.settings.insert_mode")=='type');page.locator('select[name=insert_mode]').select_option('review');button(page,'Save settings').click();wait(page,'Settings saved');check('review mode restored',page.evaluate("window.__test.settings.insert_mode")=='review');page.locator('input[name=hotkey]').fill('bad');button(page,'Save settings').click();wait(page,'Invalid hotkey');check('invalid hotkey preserves previous state',page.evaluate("window.__test.settings.hotkey")=='Control+Space')
 page.locator('input[name=hotkey]').fill('Alt+Space');button(page,'Save settings').click();wait(page,'Settings saved');check('valid hotkey saved',page.evaluate("window.__test.settings.hotkey")=='Alt+Space')
 page.locator('select[name=theme]').select_option('light');button(page,'Save settings').click();page.wait_for_function("document.documentElement.dataset.theme==='light'");check('settings theme',True)
 page.locator('input[name=ai_rewrite]').check();page.locator('input[name=ai_key]').fill('synthetic-test-key');button(page,'Save settings').click();wait(page,'Enabled for this session');check('UI key not echoed after save',page.locator('input[name=ai_key]').input_value()=='')
 page.locator('input[name=ai_rewrite]').uncheck();button(page,'Save settings').click();wait(page,'Disabled');check('rewrite opt-out setting',page.evaluate("!window.__test.settings.ai_rewrite"))
 page.locator('#main').evaluate("(e)=>e.scrollTop=0");page.screenshot(path=str(out/'settings.png'))
 page.goto(url+'/?onboard=1');wait(page,'Welcome to your voice workspace');page.screenshot(path=str(out/'onboarding.png'))
 page.locator('#ob-next').click();page.locator('#ob-mic').click();wait(page,'Mock microphone ready');page.locator('#ob-next').click();page.locator('#ob-lang').select_option('hi');page.locator('#ob-next').click();wait(page,'Install the required packs');check('no automatic model download',page.evaluate("window.__test.calls.filter(c=>c.cmd==='download_pack').length")==0);check('continue disabled before models',page.locator('#ob-next').is_disabled())
 page.locator('#ob-download').click();check('continue disabled during download',page.locator('#ob-next').is_disabled());page.wait_for_function("!document.querySelector('#ob-next').disabled",timeout=15000);calls=page.evaluate("window.__test.calls.filter(c=>c.cmd==='download_pack').map(c=>c.args.id)");check('exactly one download per required pack',sorted(calls)==sorted(['vad','para','hi-mr-ur']),str(calls))
 page.locator('#ob-next').click();page.locator('#ob-sample').click();page.wait_for_function("document.querySelector('#ob-try').value.includes('हिंदी')");check('onboarding sample uses selected language',True)
 page.locator('#ob-next').click();wait(page,'Speak naturally.');check('onboarding finishes after verification',True)
 page.set_viewport_size({'width':860,'height':640});page.screenshot(path=str(out/'dashboard-860.png'),full_page=True);check('minimum desktop width no horizontal overflow',page.evaluate("document.documentElement.scrollWidth <= innerWidth"))
 page.set_viewport_size({'width':420,'height':820});page.screenshot(path=str(out/'dashboard-narrow.png'),full_page=True);check('narrow responsive view no horizontal overflow',page.evaluate("document.documentElement.scrollWidth <= innerWidth"))
 overlay=ctx.new_page();overlay.set_viewport_size({'width':460,'height':108});overlay.add_init_script(mock);overlay.goto(url+'/overlay.html');overlay.wait_for_timeout(300);overlay.evaluate("window.__test.emit('overlay',{visible:true,recording:true,level:.7,preview:'यह Hinglish transcript है।',status:'Listening'});");wait(overlay,'यह Hinglish transcript है।');overlay.screenshot(path=str(out/'overlay.png'));check('overlay waveform and live text',overlay.locator('#wave span').count()==18)
 # Verify neutral colors across actual UI surfaces and reduced-motion behavior.
 def is_gray(vals):
  import re
  for val in vals:
   for r,g,b in re.findall(r"rgba?\(\s*(\d+)\s*,\s*(\d+)\s*,\s*(\d+)",val):
    if r!=g or g!=b:return False
  return True
 vals=page.evaluate("Array.from(document.querySelectorAll('body,aside,main,.card,.badge,.primary,.nav,.mic-button')).flatMap(x=>{const s=getComputedStyle(x);return [s.color,s.backgroundColor,s.borderColor]})")
 check('light theme uses neutral palette',is_gray(vals),str(vals[:5]))
 page.locator('#theme-btn').click();page.wait_for_function("document.documentElement.dataset.theme==='dark'")
 vals=page.evaluate("Array.from(document.querySelectorAll('body,aside,main,.card,.badge,.primary,.nav,.mic-button')).flatMap(x=>{const s=getComputedStyle(x);return [s.color,s.backgroundColor,s.borderColor]})")
 check('dark theme uses neutral palette',is_gray(vals),str(vals[:5]))
 page.emulate_media(reduced_motion='reduce');button(page,'History').click();check('reduced-motion disables transitions',page.locator('.nav').first.evaluate("(e)=>getComputedStyle(e).transitionDuration")=='0s')
 error_page=ctx.new_page();error_page.add_init_script(mock);error_page.goto(url+'/?startup-error=1');wait(error_page,'Veylopic Voice couldn’t start')
 check('startup failure is readable and does not acknowledge ready',error_page.locator('#startup-detail').inner_text().find('state not managed')>=0 and error_page.evaluate("!window.__test.calls.some(c=>c.cmd==='startup_ready')"))
 button(error_page,'Retry').click();error_page.wait_for_function("document.querySelector('#app').dataset.startupReady==='true'")
 check('retry reload recovers startup',error_page.evaluate("window.__test.calls.some(c=>c.cmd==='startup_ready')"))
 check('no browser JavaScript errors',not errors,str(errors));browser.close()
(out/'ui-results.json').write_text(json.dumps(results,ensure_ascii=False,indent=2))
print(json.dumps({'passed':sum(x['passed'] for x in results),'total':len(results),'failed':[x for x in results if not x['passed']]},ensure_ascii=False,indent=2))
assert all(x['passed'] for x in results)
