"""Measured cost of starting a fresh session vs carrying on (tools/loop/README.md "Why ~240k").
Reads Claude Code transcripts (default: every loop worktree), per session: requests until the first edit
(orientation), their cost F, context C0 then, growth g per request after it; prints medians and the handoff
size H that minimises cost per unit of work, r(H+C0)/(2g) + F/(H-C0) (docs/reviews/context-handoff-2026-11-26.html).
Prices: Opus 5.5 (cache read $0.20/M, 1-hour cache write $8/M, input $4/M, output $20/M).
Usage: python tools/loop/context_cost.py ["<transcript glob>"]"""
import json,glob,os,statistics as st,sys
R,W1,W5,I,O=0.20e-6,8e-6,5e-6,4e-6,20e-6
rows=[]
pat=sys.argv[1] if len(sys.argv)>1 else '~/.claude/projects/D--Gamedev-scrib-wt-*/*.jsonl'
if True:
    for f in glob.glob(os.path.expanduser(pat)):
        lane=f
        seen=set(); reqs=[]; first_edit=None
        for line in open(f,encoding='utf-8'):
            try: m=json.loads(line)
            except: continue
            if m.get('type')!='assistant' or m.get('isSidechain'): continue
            msg=m.get('message',{}); mid=msg.get('id'); u=msg.get('usage')
            if not u or mid in seen: 
                # still check tool use in later chunks of same id
                pass
            else:
                seen.add(mid)
                cc=u.get('cache_creation',{}) or {}
                w1=cc.get('ephemeral_1h_input_tokens',0); w5=cc.get('ephemeral_5m_input_tokens',0)
                if not (w1 or w5): w1=u.get('cache_creation_input_tokens',0)
                ctx=u.get('input_tokens',0)+u.get('cache_read_input_tokens',0)+w1+w5
                cost=u.get('cache_read_input_tokens',0)*R+w1*W1+w5*W5+u.get('input_tokens',0)*I+u.get('output_tokens',0)*O
                reqs.append((ctx,cost,u.get('output_tokens',0)))
            for c in msg.get('content',[]) or []:
                if isinstance(c,dict) and c.get('type')=='tool_use' and c.get('name') in ('Edit','Write','NotebookEdit') and first_edit is None:
                    first_edit=len(reqs)
        if len(reqs)<8 or first_edit is None: continue
        k=first_edit
        C0=reqs[k-1][0]; F=sum(c for _,c,_ in reqs[:k]); end=reqs[-1][0]; n=len(reqs)-k
        g=(end-C0)/max(n,1); tot=sum(c for _,c,_ in reqs)
        rows.append((lane,len(reqs),k,C0,F,g,end,tot))
print(f"sessions {len(rows)}")
for name,idx,fmt in [('requests',1,'{:.0f}'),('orient requests',2,'{:.0f}'),('C0 at first edit k',3,'{:.0f}'),('F orient $',4,'{:.2f}'),('g per request',5,'{:.0f}'),('end ctx k',6,'{:.0f}'),('pass $',7,'{:.2f}')]:
    v=[r[idx] for r in rows]; 
    if idx in (3,6): v=[x/1000 for x in v]
    q=st.quantiles(v,n=4)
    print(f"{name:20s} p25 {fmt.format(q[0])}  median {fmt.format(st.median(v))}  p75 {fmt.format(q[2])}")
C0=st.median([r[3] for r in rows]); F=st.median([r[4] for r in rows]); g=st.median([r[5] for r in rows])
import math
def cost(H,C0=C0,F=F,g=g): return R*(H+C0)/(2*g)+F/(H-C0)
Hs=C0+math.sqrt(2*g*F/R)
print(f"\nmedian C0 {C0/1000:.0f}k F ${F:.2f} g {g:.0f} -> optimal H {Hs/1000:.0f}k")
for H in [100e3,125e3,150e3,175e3,200e3,250e3,300e3,400e3]:
    print(f"  H {H/1000:.0f}k: " + (f"{100*(cost(H)/cost(Hs)-1):+.0f}%" if H > C0 else "below C0, no work done"))
for lab,FF in [('F p25',st.quantiles([r[4] for r in rows],n=4)[0]),('F p75',st.quantiles([r[4] for r in rows],n=4)[2])]:
    print(lab, f"${FF:.2f} -> H {(C0+math.sqrt(2*g*FF/R))/1000:.0f}k")
