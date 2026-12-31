import sys
from feats import *; import torch, csv, soundfile
from scipy.signal import resample_poly
from train2 import Net; from emb import emb
m=Net(); m.load_state_dict(torch.load("n2.pt")); m.eval(); L=131*160+400
def judge(x):
    x=np.concatenate([np.zeros(L-1280),x.astype(np.float32)]); x=x+np.random.default_rng(0).normal(size=len(x))*20
    e=emb(x); e=np.stack([e[i:i+8] for i in range(len(e)-7)])
    with torch.no_grad(): return m(torch.from_numpy(e)).numpy()
H=[];A=[];B=[];K={}
for h in ("tr_TR-dfki","it_IT-paola","ru_RU-irina","kk_KZ-raya"):
    for tag in (".0.",".b0."):
        z=np.load(glob.glob(f"out/{h}*{tag}npz")[0]); ps=np.split(z["ps"],np.cumsum(z["pl"])[:-1]); ns=np.split(z["ns"],np.cumsum(z["nl"])[:-1])
        for p,e in list(zip(ps,z["pe"]))[:80]:
            s=judge(np.concatenate([p,np.zeros(16000,np.int16)])); k=int(e)//1280; t=np.sort(s[max(0,k-1):k+6]); H.append((t[-1],t[-2])); K.setdefault(h,[]).append(t[-1])
        for n in ns[:100]:
            s=np.sort(judge(np.concatenate([n,np.zeros(6000,np.int16)]))); (A if tag==".0." else B).append((s[-1],s[-2]))
E=[]
for r in [r for r in csv.DictReader(open(glob.glob("esc/*/meta/esc50.csv")[0])) if r["esc10"]=="False"][::5]:
    x,sr=soundfile.read(glob.glob("esc/*/audio/"+r["filename"])[0]); s=np.sort(judge(resample_poly(x,160,441)*32000)); E.append((s[-1],s[-2]))
H,A,B,E=map(np.array,(H,A,B,E)); P=lambda b:1/(1+np.exp(-b))
print({k:round(float(P(np.percentile(v,10))),3) for k,v in K.items()})
for c in (0,1):
    for q in (99,97,95,92,90,85): 
        b=np.percentile(H[:,c],100-q); print(c+1,"hit",q,"bar %.3f"%P(b),"words %.3f near %.3f noise %.3f"%((A[:,c]>b).mean(),(B[:,c]>b).mean(),(E[:,c]>b).mean()))
