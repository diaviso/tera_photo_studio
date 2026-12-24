# Un RAW CC0 par marque, taille <= 32 Mo, empreinte SHA-256 verifiee avec celle du catalogue.
import json,re,os,sys,hashlib,html,urllib.request,urllib.parse,concurrent.futures as cf
base=os.path.dirname(os.path.abspath(__file__)); rows=json.load(open(f'{base}/pixls.json',encoding='utf8'))['data']
W=[('Canon','CR3'),('Canon','CR2'),('Nikon','NEF'),('Sony','ARW'),('Fujifilm','RAF'),('Panasonic','RW2'),('Olympus|OM Digital','ORF'),('Pentax|Ricoh','PEF'),('Leica','DNG'),('Google|Apple|Samsung','DNG')]
sel=[]
for m,ext in W:
    c=[]
    for r in rows:
        if not re.match(m,r[0],re.I) or 'publicdomain/zero' not in r[5]: continue
        h=re.search(r"href='([^']+)'",r[7]); s=re.search(r'>([0-9a-f]{64})<',r[7]); t=re.search(r'\(([\d.]+)MB\)',r[7])
        if h and s and t and html.unescape(h[1]).upper().endswith('.'+ext) and 5<float(t[1])<=32: c.append((r[6],r[0],r[1],float(t[1]),html.unescape(h[1]),s[1]))
    c.sort(reverse=True)                                  # depot le plus recent d'abord
    if c: sel.append((ext,)+c[0])
    else: print('aucun',m,ext)
def dl(x):
    ext,date,mk,md,mb,u,sha=x; f=re.sub(r'\W+','_',f'{mk}_{md}')+'.'+ext.lower()
    if os.path.exists(f'{base}/raw/{f}') and hashlib.sha256(open(f'{base}/raw/{f}','rb').read()).hexdigest()==sha: return dict(fichier=f,marque=mk,modele=md,mo=mb,source=u,sha256=sha,licence='CC0-1.0',empreinte_ok=True)
    try:
        p=urllib.parse.urlsplit(u); assert p.scheme=='https' and p.netloc=='raw.pixls.us'
        b=urllib.request.urlopen(urllib.request.Request(f'https://raw.pixls.us{urllib.parse.quote(p.path)}',headers={'User-Agent':'generic-client'}),timeout=240).read()
        ok=hashlib.sha256(b).hexdigest()==sha
        if ok: open(f'{base}/raw/{f}','wb').write(b)
        return dict(fichier=f,marque=mk,modele=md,mo=mb,source=u,sha256=sha,licence='CC0-1.0',empreinte_ok=ok)
    except Exception as e: return dict(fichier=f,erreur=str(e)[:120])
R=[]
with cf.ThreadPoolExecutor(2) as ex:
    for r in ex.map(dl,sel): R.append(r); print(r['fichier'],r.get('mo'),r.get('empreinte_ok'),r.get('erreur',''),flush=True)
json.dump(R,open(f'{base}/raw_sources.json','w',encoding='utf8'),indent=1)
