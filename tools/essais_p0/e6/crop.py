import cv2,json,sys,os,numpy as np
R=os.path.dirname(os.path.dirname(os.path.abspath(__file__))); J=json.load(open(f'{R}/e6/resultats.json'))
def planche(n,idx=0,c=440,ks=('classique','naif','dose','dose_fort')):
    f=sorted(J[n]['visages'],key=lambda v:-v[3])[idx]; x,y,w,h=[4*v for v in f[:4]]; q=max(c//2,int(h*1.1)); cx,cy=int(x+w/2),int(y+h*.6); T=[]
    for k in ks:
        i=cv2.imread(f'{R}/e6/out/{n}_{k}.jpg'); i=cv2.copyMakeBorder(i,q,q,q,q,cv2.BORDER_REPLICATE)[cy:cy+2*q,cx:cx+2*q]; i=cv2.resize(i,(c,c),interpolation=cv2.INTER_AREA) if 2*q>c else i[:c,:c]; cv2.rectangle(i,(0,0),(150,22),(0,0,0),-1); cv2.putText(i,f'{k} {J[n]["raccord"][k]}',(4,16),0,.5,(255,255,255),1); T.append(i)
    return np.hstack(T)
a=[x.split(':') for x in sys.argv[2:]]; cv2.imwrite(sys.argv[1],np.vstack([planche(n,int(i)) for n,i in a]),[1,92])
