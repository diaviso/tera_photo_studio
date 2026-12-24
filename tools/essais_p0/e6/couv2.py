import sys,os,glob,cv2; sys.path.insert(0,os.path.dirname(os.path.abspath(__file__)))
import couverture as c
n={}
for f in sorted(glob.glob(f'{c.R}/photos/*.jpg')):
    hr=cv2.imread(f); s=960/max(hr.shape[:2]); im=cv2.resize(hr,None,fx=s,fy=s,interpolation=cv2.INTER_AREA); e,F,P,w=c.etat(im)
    d=sum(x[1]<.8 for x in F); sans=[x for x in w if 'sans visage' in x or 'aucun' in x]; k='UNCERTAIN' if sans or len(F)>12 or d>3 else ('RELIABLE' if F else 'NONE_FOUND'); n.setdefault(k,[]).append(os.path.basename(f)[:-4])
for k,v in n.items(): print(k,len(v),' '.join(v))
