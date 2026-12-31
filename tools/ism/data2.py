import sys; from feats import *
import soundfile, csv
from emb import emb
N=131*160+400
from scipy.signal import resample_poly
part,parts=int(sys.argv[1]),int(sys.argv[2]); rng=np.random.default_rng(100+part)
HOLD=("tr_TR-dfki","it_IT-paola","ru_RU-irina","kk_KZ-raya")
esc=[r for r in csv.DictReader(open(glob.glob("esc/*/meta/esc50.csv")[0])) if r["esc10"]=="True"]
noise=[]
for r in esc:
    x,sr=soundfile.read(glob.glob("esc/*/audio/"+r["filename"])[0],dtype="float32"); noise.append(resample_poly(x,160,441).astype(np.float32))
def load(f):
    z=np.load(f); ps=np.split(z["ps"],np.cumsum(z["pl"])[:-1]); ns=np.split(z["ns"],np.cumsum(z["nl"])[:-1]); return ps,z["pa"],z["pe"],ns
def room():
    t=rng.uniform(.05,.5); n=int(t*R); h=rng.normal(size=n)*np.exp(-6.9*np.arange(n)/n); h=h*rng.uniform(.02,.25); h[0]=1; return h.astype(np.float32)
def colour():
    k=rng.integers(4)
    if k==0: return rng.normal(size=N).astype(np.float32)
    if k==1: return lfilter([1],[1,-.97],rng.normal(size=N)).astype(np.float32)
    if k==2:
        t=np.arange(N)/R; f=rng.uniform(50,400); return sum(np.sin(2*np.pi*f*h*t+rng.uniform(0,6))/h for h in range(1,6)).astype(np.float32)
    x=noise[rng.integers(len(noise))]; a=rng.integers(len(x)-N); return x[a:a+N]
def dress(x,allneg):
    x=x.astype(np.float32)/32768
    if rng.random()<.5: x=fftconvolve(x,room())[:N]
    if rng.random()<.5:
        a=rng.uniform(-.6,.6); x=lfilter([1,-a],[1],x)
    if rng.random()<.25: x=lfilter([1,-1],[1,-rng.uniform(.9,.99)],x)
    lvl=np.sqrt(np.mean(x**2))+1e-6
    if rng.random()<.75:
        n=colour(); n=n/(np.sqrt(np.mean(n**2))+1e-6); x=x+n*lvl*10**(-rng.uniform(3,35)/20)
    if rng.random()<.2:
        o=allneg[rng.integers(len(allneg))].astype(np.float32)/32768; o=np.resize(o,N); x=x+o*10**(-rng.uniform(8,22)/20)
    x=x*10**(rng.uniform(-34,0)/20)/(np.abs(x).max()+1e-6)
    if rng.random()<.1: x=np.clip(x*rng.uniform(2,8),-1,1)
    return x+rng.normal(size=N)*10**(-rng.uniform(60,85)/20)
def cut(x,end,same=False):
    """The window that ends there; the voice made higher or lower, faster or slower."""
    f=1. if same else rng.choice([1.,rng.uniform(.80,1.25)],p=[.3,.7]); M=int(N*f); y=plain(x,end,M)
    return y if M==N else np.interp(np.linspace(0,M-1,N),np.arange(M),y).astype(np.int16)
def plain(x,end,N):
    a=int(end)-N; lead=max(0,-a); y=x[max(0,a):max(0,int(end))]; y=np.concatenate([np.zeros(lead,np.int16),y]); return np.concatenate([y,np.zeros(N-len(y),np.int16)])
X,Y,G=[],[],[]
files=sorted(f for f in glob.glob("out/*.npz"))
for fi,f in enumerate(files):
    ps,pa,pe,ns=load(f); held=any(h in f for h in HOLD)
    if fi%parts!=part: continue
    def add(x,y):
        X.append(emb(np.clip(dress(x,ns)*32768,-32768,32767)).astype(np.float16)); Y.append(y); G.append(held and fi<9999)
    for p,a,e in zip(ps,pa,pe):
        # Sometimes other speech stands before it or after it.
        pre=ns[rng.integers(len(ns))] if rng.random()<.35 else np.zeros(0,np.int16)
        gap=np.zeros(rng.integers(0,8000),np.int16); whole=np.concatenate([pre,gap,p,np.zeros(R,np.int16)]); off=len(pre)+len(gap)
        for _ in range(6 if not held else 1): add(cut(whole,off+e+rng.uniform(.02,.30)*R),1)
        L=(e-a)
        # Not all of it yet, and long past.
        add(cut(whole,off+a+L*rng.uniform(.2,.62)),0)
        add(cut(whole,off+e+rng.uniform(.62,1.1)*R),2)
    for n in ns:
        for _ in range(2): add(cut(np.concatenate([n,np.zeros(8000,np.int16)]),rng.uniform(4000,len(n)+7000)),0)
    print(f,len(X),flush=True)
for _ in range(9000//parts):
    # Only noise, loud and near.
    k=rng.integers(3); x=noise[rng.integers(len(noise))]; a=rng.integers(len(x)-N); x=x[a:a+N] if k else colour()
    x=x/(np.abs(x).max()+1e-6)*rng.uniform(.05,1)*30000; add(x.astype(np.int16),0)
np.savez(f"e{part}.npz",X=np.stack(X),Y=np.array(Y),G=np.array(G)); print("BITDI",len(X))
