import json,glob,subprocess,os,sys
corpus=sys.argv[1]; out=[]
env=dict(os.environ,AETHER_SENSE='activity',AETHER_SENSE_TRACE='1')
for js in sorted(glob.glob(corpus+'/*.json')):
    d=json.load(open(js)); wav=js[:-5]+'.wav'
    if not os.path.exists(wav): continue
    segs=[(a,b+8) for s in d['sources'] for a,b in s.get('segments',[])]
    p=subprocess.run(['/tmp/ca/cand5g-aetherd','--busy-trace',wav,'--bandwidth',str(d['bandwidth']),'--busy-variant','normalised'],env=env,capture_output=True,text=True)
    for l in p.stderr.splitlines():
        if not l.startswith('ACT'): continue
        f=l.split(); t=float(f[1])
        if f[6]!='true' or any(a<=t<b for a,b in segs): continue
        try: out.append((os.path.basename(js)[:-5],t,float(f[4])-float(f[5]),float(f[7])-float(f[5])))
        except ValueError: pass
json.dump(out,open(sys.argv[2],'w'))
