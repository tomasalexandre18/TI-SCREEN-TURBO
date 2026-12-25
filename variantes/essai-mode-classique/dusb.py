import ctypes as C, ctypes.wintypes as W, struct, time
from lien import k,ouvrir
class O(C.Structure): _fields_=[('i',C.c_void_p),('ih',C.c_void_p),('o',W.DWORD),('oh',W.DWORD),('ev',W.HANDLE)]
k.CreateEventW.restype=W.HANDLE
for f in (k.ReadFile,k.WriteFile): f.argtypes=[W.HANDLE,C.c_void_p,W.DWORD,C.c_void_p,C.POINTER(O)]
k.WaitForSingleObject.argtypes=[W.HANDLE,W.DWORD]; k.GetOverlappedResult.argtypes=[W.HANDLE,C.POINTER(O),C.POINTER(W.DWORD),W.BOOL]
k.CancelIoEx.argtypes=[W.HANDLE,C.POINTER(O)]
class Err(Exception): pass
class Ti:
    def __init__(s,trace=False):
        s.h=ouvrir()
        if s.h<=0: raise Err(f'ouverture {-s.h}')
        s.buf=b''; s.max=1018; s.trace=trace
    def io(s,f,b,n,ms):
        o=O(); o.ev=k.CreateEventW(None,True,False,None); r=W.DWORD()
        try:
            if not f(s.h,b,n,None,C.byref(o)):
                e=C.get_last_error()
                if e!=997: raise Err(f'erreur Windows {e}')
                if k.WaitForSingleObject(o.ev,ms):
                    k.CancelIoEx(s.h,C.byref(o)); ok=k.GetOverlappedResult(s.h,C.byref(o),C.byref(r),True)
                    if ok and r.value: return r.value
                    raise Err('pas de reponse')
            if not k.GetOverlappedResult(s.h,C.byref(o),C.byref(r),True): raise Err(f'erreur Windows {C.get_last_error()}')
            return r.value
        finally: k.CloseHandle(o.ev)
    def lire(s,n,ms=4000):
        while len(s.buf)<n:
            b=C.create_string_buffer(1024); q=s.io(k.ReadFile,b,1024,ms); s.buf+=b.raw[:q]
            if s.trace: print('  <',b.raw[:min(q,24)].hex(' '),q)
        r,s.buf=s.buf[:n],s.buf[n:]; return r
    def ecrire(s,d):
        if s.trace: print('  >',d[:24].hex(' '),len(d))
        s.io(k.WriteFile,C.create_string_buffer(d,len(d) or 1),len(d),4000)
        if d and len(d)%64==0 and d[4]==4: s.io(k.WriteFile,C.create_string_buffer(1),0,2000)
    def brut(s,t,d): s.ecrire(struct.pack('>IB',len(d),t)+d)
    def recu(s,ms=4000):
        n,t=struct.unpack('>IB',s.lire(5,ms))
        if n>1023: raise Err(f'paquet absurde {n}')
        return t,s.lire(n,ms)
    def ack(s):
        t,d=s.recu()
        if t==1: s.brut(2,struct.pack('>I',min(s.max,struct.unpack('>I',d)[0]))); t,d=s.recu()
        if t!=5: raise Err(f'accuse attendu, recu {t} {d[:16].hex()}')
    def envoyer(s,ty,d=b''):
        tout=struct.pack('>IH',len(d),ty)+d
        while True:
            m,tout=tout[:s.max],tout[s.max:]
            s.brut(3 if tout else 4,m); s.ack()
            if not tout: return
    def recevoir(s,ms=8000):
        while True:
            tout=b''
            while True:
                t,d=s.recu(ms)
                if t==1: s.brut(2,struct.pack('>I',min(s.max,struct.unpack('>I',d)[0]))); continue
                if t not in(3,4): raise Err(f'donnees attendues, recu {t} {d[:16].hex()}')
                tout+=d; s.brut(5,b'\xe0\0')
                if t==4: break
            n,ty=struct.unpack('>IH',tout[:6]); d=tout[6:]
            if ty==0xEE00: raise Err('refus de la calculatrice, code '+d.hex())
            if ty==0xBB00: time.sleep(int.from_bytes(d[:4],'big')/1e6 if len(d)>=4 and int.from_bytes(d[:4],'big')<3e6 else .1); continue
            return ty,d
    def debut(s):
        s.brut(1,struct.pack('>I',1024)); t,d=s.recu()
        if t!=2: raise Err(f'taille attendue, recu {t} {d.hex()}')
        s.max=min(1018,struct.unpack('>I',d)[0]); s.envoyer(1,struct.pack('>5H',3,1,0,0,0x7d0)); t,_=s.recevoir()
        if t!=0x12: raise Err(f'mode {t:x}')
    def params(s,*ids):
        s.envoyer(7,struct.pack(f'>H{len(ids)}H',len(ids),*ids)); t,d=s.recevoir(); r={}; j=2
        for _ in ids:
            i,ko=struct.unpack('>HB',d[j:j+3]); j+=3
            if not ko: n=struct.unpack('>H',d[j:j+2])[0]; r[i]=d[j+2:] if len(ids)==1 else d[j+2:j+2+n]; j+=2+n
        return r
    def liste(s):
        s.envoyer(9,struct.pack('>I3H',3,1,2,3)+bytes([0,1,0,1,0,1,1])); L=[]
        while True:
            t,d=s.recevoir()
            if t==0xDD00: return L
            j=1+(d[0]+1 if d[0] else 0); n=d[j]; nom=d[j+1:j+1+n]; j+=1+(n+1 if n else 0); c=struct.unpack('>H',d[j:j+2])[0]; j+=2; a={}
            for _ in range(c):
                i,ko=struct.unpack('>HB',d[j:j+3]); j+=3
                if not ko: m=struct.unpack('>H',d[j:j+2])[0]; a[i]=d[j+2:j+2+m]; j+=2+m
            L.append((nom,a[2][3],int.from_bytes(a[1],'big'),bool(a.get(3,b'\0')[0])))
    def ecran(s,f):
        from PIL import Image
        import numpy as np
        d=s.params(0x22)[0x22]; v=np.frombuffer(d[:153600],'<u2').reshape(240,320).astype(np.uint32)
        Image.fromarray(np.dstack([(v>>11)*255//31,(v>>5&63)*255//63,(v&31)*255//31]).astype(np.uint8)).save(f); return len(d)
    def touche(s,c):
        s.envoyer(0x11,bytes([0,0,3])+(struct.pack('>H',c) if c<256 else struct.pack('<H',c))); return s.recevoir()[0]
    def fermer(s): k.CloseHandle(s.h)
def _mettre(s,f):
    d=open(f,'rb').read(); assert d[:8]==b'**TI83F*' and sum(d[55:-2])&0xffff==int.from_bytes(d[-2:],'little')
    n=int.from_bytes(d[57:59],'little'); ty=d[59]; nom=d[60:68].rstrip(b'\0'); v=d[68]; ar=d[69]>>7; c=d[72:72+n]; assert len(c)==n and 72+n+2==len(d)
    at=[(2,bytes([0xF0,0x0F,0,ty])),(3,bytes([ar])),(8,bytes([0,0,0,v]))]
    p=bytes([0,len(nom)])+nom+b'\0'+struct.pack('>IBH',n,1,3)+b''.join(struct.pack('>HH',i,len(x))+x for i,x in at)
    s.envoyer(0xB,p); t,_=s.recevoir(20000); assert t==0xAA00,hex(t)
    s.envoyer(0xD,c); t,_=s.recevoir(20000); assert t==0xAA00,hex(t)
    s.envoyer(0xDD00); return nom,ty,n,bool(ar)
Ti.mettre=_mettre
