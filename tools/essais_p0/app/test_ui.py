# E8 : ouvre l'application reelle, clique et lit l'ecran, par le protocole WebDriver officiel (msedgedriver). Sans dependance.
import json,subprocess,time,urllib.request,base64,sys,os
app,drv,out=[os.path.abspath(a) for a in sys.argv[1:4]]; P=9515+os.getpid()%400; B=f'http://127.0.0.1:{P}'
def q(m,p,d=None,t=60):
    r=urllib.request.Request(B+p,method=m,data=None if d is None else json.dumps(d).encode(),headers={'Content-Type':'application/json'})
    try: return json.load(urllib.request.urlopen(r,timeout=t))['value']
    except urllib.error.HTTPError as e: raise SystemExit('WebDriver : '+json.loads(e.read())['value']['message'][:400])
D=subprocess.Popen([drv,f'--port={P}'],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL); R={}
try:
    for _ in range(50):
        try: q('GET','/status',t=2); break
        except Exception: time.sleep(.1)
    t=time.time(); s=q('POST','/session',{'capabilities':{'alwaysMatch':{'browserName':'webview2','ms:edgeOptions':{'binary':app,'args':[]}}}}); S='/session/'+s['sessionId']; R['demarrage_s']=round(time.time()-t,2); R['webview2']=s['capabilities'].get('browserVersion')
    el=lambda c:list(q('POST',S+'/element',{'using':'css selector','value':c}).values())[0]; js=lambda x,*a:q('POST',S+'/execute/sync',{'script':x,'args':list(a)})
    for _ in range(50):
        if js("return document.querySelector('#vue').width")==1600: break
        time.sleep(.1)
    R['titre']=q('GET',S+'/title'); R['erreur']=js("return document.querySelector('#etat').textContent"); R['ouvre']=js("return document.querySelector('#vue').width+'x'+document.querySelector('#vue').height")
    moy="const c=document.querySelector('#vue'),d=c.getContext('2d').getImageData(0,0,c.width,c.height).data;let s=0;for(let i=0;i<d.length;i+=404)s+=d[i];return s/(d.length/404)"
    a=js(moy); e=el('#ev')                                 # le curseur au clavier, comme un utilisateur
    q('POST',S+f'/element/{e}/value',{'text':'\ue014'*20}); time.sleep(.6); b=js(moy); R['exposition']=[round(a,1),round(b,1),js("return document.querySelector('#ev').value")]
    q('POST',S+f"/element/{el('#zero')}/click",{}); time.sleep(.4); R['remise_a_zero']=round(js(moy),1)==round(a,1)
    R['reseau_bloque']=q('POST',S+'/execute/async',{'script':"const f=arguments[0];fetch('https://example.com').then(()=>f('PASSE'),e=>f('refuse : '+e.message))",'args':[]})
    for mode in('messages','memoire'):
        js("document.body.dataset.transport=arguments[0];delete document.querySelector('#mesures').dataset.p95",mode); q('POST',S+f"/element/{el('#mesurer')}/click",{})
        for _ in range(300):
            if js("return document.querySelector('#mesures').dataset.p95||''"): break
            time.sleep(.1)
        R[mode]=js("return document.querySelector('#mesures').textContent").split('\n'); time.sleep(.3)
    R['image_identique']=round(js(moy),1)==round(a,1)
    R['dpr']=js('return [devicePixelRatio,innerWidth,innerHeight]')
    open(out+'/fenetre.png','wb').write(base64.b64decode(q('GET',S+'/screenshot'))); q('DELETE',S)
finally: D.kill()
json.dump(R,open(out+'/test_ui.json','w',encoding='utf8'),ensure_ascii=False,indent=1); print(json.dumps(R,ensure_ascii=False,indent=1))
