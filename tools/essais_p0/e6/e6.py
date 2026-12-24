# E6 : prototype jetable. Raccord entre zone protegee (classique) et fond (IA dosee).
import cv2,numpy as np,onnxruntime as ort,sys,glob,os,json,time,concurrent.futures as cf
ort.set_default_logger_severity(3); cv2.setNumThreads(4)
R=os.path.dirname(os.path.dirname(os.path.abspath(__file__))); so=ort.SessionOptions(); so.intra_op_num_threads=4
S=lambda n:ort.InferenceSession(f'{R}/modeles/{n}.onnx',so,providers=(['DmlExecutionProvider'] if n.startswith('realesr') and os.environ.get('GPU') else [])+['CPUExecutionProvider'])
SR=S('realesr_general_x4v3'); SEG=S('selfie_multiclass')
lin=lambda x:np.where(x<=.04045,x/12.92,((np.clip(x,0,1)+.055)/1.055)**2.4).astype(np.float32)
enc=lambda x:np.where(np.clip(x,0,1)<=.0031308,np.clip(x,0,1)*12.92,1.055*np.clip(x,0,1)**(1/2.4)-.055).astype(np.float32)
def faces(lr):
    h,w=lr.shape[:2]; out=[]
    for k in (1.,2.):                                   # deux echelles
        d=cv2.FaceDetectorYN.create(f'{R}/modeles/yunet.onnx','',(int(w*k),int(h*k)),.5,.3,500); im=cv2.resize(lr,(int(w*k),int(h*k)))
        r=d.detect(im)[1]; out+=[] if r is None else [(*(x[:4]/k),x[14]) for x in r]
    keep=[]
    for f in sorted(out,key=lambda f:-f[4]):
        if all(max(0,min(f[0]+f[2],g[0]+g[2])-max(f[0],g[0]))*max(0,min(f[1]+f[3],g[1]+g[3])-max(f[1],g[1]))<.4*min(f[2]*f[3],g[2]*g[3]) for g in keep): keep.append(f)
    return keep
def head_mask(lr,fs):
    H,W=lr.shape[:2]; M=np.zeros((H,W),np.float32)
    for x,y,w,h,s in fs:
        cx,cy=x+w/2,y+h/2; e=np.zeros((H,W),np.float32); cv2.ellipse(e,((float(cx),float(cy-.05*h)),(float(1.5*w),float(1.75*h)),0),1.,-1); M=np.maximum(M,e)
        if h>=24:                                       # segmentation cheveux/visage/cou sur recadrage
            q=int(max(w,h)*1.9); x0,x1,y0,y1=[int(v) for v in (max(0,cx-q),min(W,cx+q),max(0,cy-q*.9),min(H,cy+q*1.1))]; c=lr[y0:y1,x0:x1,::-1]
            l=SEG.run(None,{SEG.get_inputs()[0].name:(cv2.resize(c,(256,256)).astype(np.float32)/255)[None]})[0][0]; l=np.exp(l-l.max(-1,keepdims=True)); p=l/l.sum(-1,keepdims=True)
            m=(cv2.resize(p[...,1]+p[...,3],(x1-x0,y1-y0))>.35).astype(np.uint8); n,lab=cv2.connectedComponents(m); i=lab[min(int(cy)-y0,lab.shape[0]-1),min(int(cx)-x0,lab.shape[1]-1)]
            if i: M[y0:y1,x0:x1]=np.maximum(M[y0:y1,x0:x1],(lab==i).astype(np.float32))
    k=max(3,int(.02*max(H,W))|1); return cv2.dilate(M,cv2.getStructuringElement(2,(k//2|1,k//2|1)))
def sr(lr):
    x=(lr[...,::-1].astype(np.float32)/255).transpose(2,0,1)[None]; return np.clip(SR.run(None,{SR.get_inputs()[0].name:x})[0][0].transpose(1,2,0),0,1)[...,::-1]
hp=lambda g:g-cv2.GaussianBlur(g,(0,0),2.)
def rac(O,B,M,D,size):                                  # rapport d'energie de detail couronne exterieure / interieure, normalise par B
    g=lambda I:hp(cv2.cvtColor(I,cv2.COLOR_BGR2GRAY)); a=(D>2)&(D<.35*size); b=(M>.5)&(cv2.distanceTransform((M>.5).astype(np.uint8),2,5)<.35*size)
    if a.sum()<500 or b.sum()<500: return None
    r=lambda I:(lambda q:np.sqrt(np.mean(q[a]**2))/ (np.sqrt(np.mean(q[b]**2))+1e-6))(g(I)); return float(r(O)/r(B))
def variants(lr):
    H,W=lr.shape[:2]; fs=faces(lr); m=head_mask(lr,fs); X=(W*4,H*4); t=time.time()
    B=np.clip(cv2.resize(lr,X,interpolation=cv2.INTER_LANCZOS4).astype(np.float32)/255,0,1)
    occ=cv2.inpaint(lr,(cv2.dilate(m,np.ones((3,3)))>0).astype(np.uint8),3,cv2.INPAINT_TELEA) if fs else lr
    C=sr(occ); ts=time.time()-t; M=(cv2.resize(m,X)>.5).astype(np.float32); D=cv2.distanceTransform((M<.5).astype(np.uint8),2,5)
    size=4*float(np.median([f[3] for f in fs])*1.75) if fs else 0; o={}
    def comp(al,band,grain):
        A=al*np.clip(D/max(band,1),0,1) if fs else np.full_like(D,al); a=A[...,None]; O=enc(lin(B)+a*(lin(C)-lin(B)))
        if grain and fs:                                # accorde le bruit residuel du fond a celui de la zone protegee
            n=lambda I,s:1.4826*np.median(np.abs(hp(cv2.cvtColor(I,cv2.COLOR_BGR2GRAY))[s])); inn=M>.5; out=(D>band)&(D<band+2*size)
            if out.sum()>999:
                d=max(0,n(B,out)**2-n(O,out)**2)**.5; g=cv2.GaussianBlur(np.random.default_rng(7).normal(0,1,D.shape).astype(np.float32),(0,0),1.3); O=np.clip(O+(d*g/g.std()*np.clip(D/max(band,1),0,1))[...,None],0,1)
        return O if not fs else np.where(M[...,None]>.5,B,O)
    P={'naif':(1.,8,0),'dose':(.5,.5*size,1),'dose_fort':(.7,.5*size,1),'dose_max':(1.,.5*size,1),'classique':(0.,1,0)}
    for k,p in P.items(): O=comp(*p); assert not fs or np.array_equal(O[M>.5],B[M>.5]); o[k]=(O,rac(O,B,M,D,size) if fs else None)
    return o,fs,M,ts
if __name__=='__main__':
    os.makedirs(f'{R}/e6/out',exist_ok=True); res={}
    def one(f):
        n=os.path.basename(f)[:-4]; hr=cv2.imread(f); s=float(os.environ.get('LR','640'))/max(hr.shape[:2]); lr=cv2.resize(hr,None,fx=s,fy=s,interpolation=cv2.INTER_AREA)
        nuit=os.environ.get('NUIT'); sg=12 if nuit else 3; n+='-nuit' if nuit else ''; lr=lr*.45 if nuit else lr
        lr=np.clip(lr+np.random.default_rng(1).normal(0,sg,lr.shape),0,255).astype(np.uint8); lr=cv2.imdecode(cv2.imencode('.jpg',lr,[1,88])[1],1)
        o,fs,M,ts=variants(lr)
        for k,(O,_) in o.items(): cv2.imwrite(f'{R}/e6/out/{n}_{k}.jpg',(O*255+.5).astype(np.uint8),[1,94])
        cv2.imwrite(f'{R}/e6/out/{n}_masque.png',(M*255).astype(np.uint8)); return n,dict(visages=[[round(float(v),2) for v in x] for x in fs],raccord={k:v[1] and round(v[1],2) for k,v in o.items()},sr_s=round(ts,1),dim=list(lr.shape[:2]))
    fl=[f for a in sys.argv[1:] for f in glob.glob(f'{R}/photos/{a}')]
    with cf.ThreadPoolExecutor(1 if os.environ.get('GPU') else 3) as ex:
        for n,r in ex.map(one,fl): res[n]=r; print(n,'visages',len(r['visages']),'raccord',r['raccord'],'IA',r['sr_s'],'s',flush=True); json.dump(res,open(f'{R}/e6/res_{os.getpid()}.json','w'))
    p=f'{R}/e6/res_{os.getpid()}.json'; old=json.load(open(p)) if os.path.exists(p) else {}; old.update(res); json.dump(old,open(p,'w'),indent=1)
