import datetime as dt
import sys

import openpyxl
out = sys.argv[1]
wb = openpyxl.Workbook()
lk = wb.active; lk.title = "Lookup"; lk.append(["code", "label"]); lk.append(["A", "alpha"]); lk.sheet_state = "hidden"
s = wb.create_sheet("Summary")
s.append(["id_text","name","count","ratio","flag","day","stamp","note","empty_col"])
s.append(["00123","علي أحمد",12,1.5,True,dt.date(2024,1,15),dt.datetime(2024,1,15,10,30,5),'line1\nline2, "quoted"',None])
s.append(["007","Zoë ☃ 日本",-3,0.25,False,dt.date(2023,12,31),dt.datetime(2023,12,31,23,59,59),"plain",None])
s.append(["0",None,0,0.0,True,dt.date(2024,2,29),dt.datetime(2024,2,29),None,None])
for r in (2,3,4): s.cell(r,6).number_format = "yyyy-mm-dd"; s.cell(r,7).number_format = "yyyy-mm-dd hh:mm:ss"
s2 = wb.create_sheet("Second"); s2.append(["x","y"]); s2.append([1,"one"]); s2.append([2,"two"])
wb.active = 1
wb.save(f"{out}/openpyxl-book.xlsx")
with open(f"{out}/text_ids.csv","w",encoding="utf-8",newline="") as f:
    f.write('zip,sku,qty,note\r\n02134,000042,5,a\r\n10001,000007,6,"b,""c"""\r\n00501,1,,"d\ne"\r\n')
