import sys,time
sys.path.insert(0,sys.argv[1]); S=sys.argv[2]
from dusb import *
import numpy as np
def ses(f):
    t=Ti()
    try: t.debut(); return f(t)
    finally: t.fermer(); time.sleep(.3)
def menu(t):  # vrai si la liste du menu est a l'ecran (zone vide a l'accueil)
    v=np.frombuffer(t.params(0x22)[0x22][:153600],'<u2').reshape(240,320); return bool((v[60:230,:200]==0).sum()>1000)
def fichier(t,nom,ty):
    a=time.perf_counter()
    t.envoyer(0xC,bytes([0,len(nom)])+nom+b'\0\1'+b'\xff'*4+struct.pack('>3H',2,1,3)+struct.pack('>HHH',1,0x11,4)+bytes([0xF0,0x0F,0,ty])+b'\0\0')
    try:
        ty1,d=t.recevoir(); r=hex(ty1)
        if ty1==0xA: ty2,c=t.recevoir(); r+=f' {hex(ty2)} {len(c)} octets'
    except Err as e: r=str(e)
    return r,f'{1000*(time.perf_counter()-a):.0f} ms'
debut=time.time()
for nom,op in [('session seule',lambda t:None),('parametres',lambda t:len(t.params(1,2,3,0xB,0x37))),
               ('fichier present',lambda t:fichier(t,b'LibLoad',21)),('fichier absent',lambda t:fichier(t,b'ZZZQ',21)),('liste',lambda t:len(t.liste()))]:
    if time.time()-debut>50: print('temps ecoule, reste non teste :',nom); break
    try:
        ses(lambda t:(t.touche(0x40),time.sleep(.4),t.touche(0x2D),time.sleep(.5)))
        a=ses(menu); r=ses(op); time.sleep(.4); b=ses(menu)
        print(nom,'| menu avant',a,'apres',b,'|',r,flush=True)
    except Exception as e: print(nom,'ECHEC',type(e).__name__,e,flush=True)
try: ses(lambda t:t.touche(0x40)); print('retour accueil')
except Exception as e: print('ECHEC retour',e)
