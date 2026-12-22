# Prints the fictional statement behind statement.pdf as HTML. Print it to PDF
# with Chrome. statement-locked.pdf is the same file with the password "fixture".
import sys
de = "--de" in sys.argv
def money(c):
    s=f"{abs(c)//100:,}.{abs(c)%100:02}"
    return s.translate(str.maketrans(",.",".,"))+" €" if de else "€"+s
T=(["Zinsen","Kartentransaktion","Überweisung","Handel","SEPA-Lastschrift","Bonus"] if de else ["Interest Payment","Card Transaction","Transfer","Trade","Direct Debit","Reward"])
M=("Nov.","Dez.") if de else ("Nov","Dec")
rows=[("30",0,"2026",0,"Interest payment",317),("01",1,"2026",1,"SPAR LJUBLJANA",-2345),
("01",1,"2026",2,"Incoming transfer from ANA PRIMER (LT001234500000000001)",50000),
("02",1,"2026",3,"Savings plan execution IE00B4L5Y983 iShares III plc - iShares Core MSCI World UCITS ETF USD (Acc), quantity: 0.482387",-5000),
("02",1,"2026",1,"KAVARNA PRIMER",-350),("02",1,"2026",1,"KAVARNA PRIMER",-350),
("03",1,"2026",4,"Sepa Direct Debit transfer to PRIMER ELEKTRIKA D.O.O.",-4210),("03",1,"2026",5,"Your Saveback payment",124),
("04",1,"2026",1,"SPAR LJUBLJANA",799)]
rows+=[(f"{5+i//4:02}",1,"2026",1,f"TRGOVINA PRIMER {i} WITH A LONG NAME THAT WRAPS OVER TWO LINES IN THE COLUMN" if i%5==0 else f"PEKARNA PRIMER {i}",-(100+i*37)) for i in range(24)]
op=123456; b=op; body=""
for d,m,y,t,desc,c in rows:
    b+=c
    body+=f"<tr><td>{d} {M[m]} {y}</td><td>{T[t]}</td><td>{desc}</td><td>{money(c) if c>0 else ''}</td><td>{money(c) if c<0 else ''}</td><td>{money(b)}</td></tr>"
i=sum(r[5] for r in rows if r[5]>0); o=-sum(r[5] for r in rows if r[5]<0)
H=["DATUM","TYP","BESCHREIBUNG","ZAHLUNGSEINGANG","ZAHLUNGSAUSGANG","SALDO"] if de else ["DATE","TYPE","DESCRIPTION","MONEY IN","MONEY OUT","BALANCE"]
S=["PRODUKT","ANFANGSSALDO","ZAHLUNGSEINGANG","ZAHLUNGSAUSGANG","ENDSALDO"] if de else ["PRODUCT","OPENING BALANCE","MONEY IN","MONEY OUT","ENDING BALANCE"]
th=lambda h:"<tr>"+"".join(f"<th>{x}</th>" for x in h)+"</tr>"
print(f"""<meta charset=utf8><style>@page{{size:A4;margin:18mm 14mm}}body{{font:9px Helvetica}}table{{width:100%;border-collapse:collapse}}thead{{display:table-header-group}}
td,th{{text-align:left;padding:5px 4px;vertical-align:middle;border-bottom:1px solid #ddd}}tr{{break-inside:avoid}}th{{font-size:7px}}.t td:nth-child(1){{width:32px}}.t td:nth-child(2){{width:74px}}.t td:nth-child(n+4){{width:70px;white-space:nowrap}}</style>
<p>TRADE REPUBLIC BANK GMBH BRUNNENSTRASSE 19-21 10119 BERLIN</p><p>MAJA PRIMER {'DATUM' if de else 'DATE'} 30 {M[0]} 2026 - 31 {M[1]} 2026<br>Primerjeva 1 IBAN DE00100123450000000001<br>BIC TRBKDEBBXXX</p>
<h3>{'KONTOÜBERSICHT' if de else 'ACCOUNT STATEMENT SUMMARY'}</h3><table>{th(S)}<tr><td>{'Cashkonto' if de else 'Current account'}</td><td>{money(op)}</td><td>{money(i)}</td><td>{money(o)}</td><td>{money(b)}</td></tr></table>
<h3>{'UMSATZÜBERSICHT' if de else 'ACCOUNT TRANSACTIONS'}</h3><table class=t><thead>{th(H)}</thead>{body}</table>
<h3>{'BARMITTELÜBERSICHT' if de else 'BALANCE OVERVIEW'}</h3><p>Sample Fund IE000GWTNRJ7 2.000,00 1,00 € 2.000,00 €</p><p>Fictional sample. Not a bank document.</p>""")
