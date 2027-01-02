function commercePack({add,r,t,e,c,g,s}){
  const times=(n,f)=>Array.from({length:n},(_,i)=>f(i)).flat();
  const each=(list,f)=>list.map(f).flat();
  const card=(x,y,w,h)=>[r(x,y,w,h,c.line,13,s),r(x+1,y+1,w-2,h-2,c.bg,12)];
  const btn=(x,y,w,label,fill=c.accent,ink=c.onAccent)=>[r(x,y,w,40,fill,g),t(x+16,y+12,w-24,14,ink,label,true)];
  const dash=(x,y,n)=>times(n,(i)=>[r(x+i*12,y,6,2,c.line)]);

  // shopping
  add("Product Buy Box","상품 구매 카드",()=>[...card(64,8,232,244),r(80,24,200,104,c.soft,g),e(148,44,64,64,c.accent),
    t(80,140,200,14,c.ink,"Trail Runner Shoes",true),t(80,164,96,20,c.ink,"$89",true),t(180,170,88,12,c.success,"In stock"),
    ...btn(80,196,200,"Add to cart")]);
  add("Size Picker Grid","사이즈 선택판",()=>[...card(32,40,296,176),t(48,56,120,16,c.ink,"Select size",true),t(236,58,80,12,c.accent,"Size guide"),
    ...times(8,(i)=>{const x=48+(i%4)*68,y=88+Math.floor(i/4)*48;return[r(x,y,60,40,i===2?c.accent:c.soft,g),
      t(x+20,y+13,32,13,i===2?c.onAccent:i===7?c.muted:c.ink,String(38+i)),...(i===7?[r(x+12,y+20,36,2,c.muted)]:[])];}),
    t(48,188,240,12,c.danger,"Only 2 left in size 40")]);
  add("Mini Cart Drawer","미니 장바구니",()=>[r(0,0,360,260,c.line),r(88,0,272,260,c.bg,0,s),t(104,16,160,16,c.ink,"Your cart (2)",true),t(332,16,20,14,c.muted,"x"),
    ...each(["Canvas Tote","Wool Socks"],(n,i)=>[r(104,48+i*64,48,48,c.soft,g),t(164,54+i*64,112,13,c.ink,n),
      t(164,76+i*64,80,12,c.muted,"Qty 1"),t(304,54+i*64,48,13,c.ink,i?"$12":"$28",true)]),
    r(104,180,240,2,c.line),t(104,192,100,13,c.muted,"Subtotal"),t(300,192,48,14,c.ink,"$40",true),...btn(104,212,240,"Checkout")]);
  add("Wishlist Saved Item","찜한 상품",()=>[...card(16,64,328,128),r(32,80,96,96,c.soft,12),r(56,104,48,48,c.line,24),
    t(144,82,140,14,c.ink,"Ceramic Vase",true),e(300,80,28,28,c.danger),t(309,86,16,14,c.onAccent,"+",true),
    t(144,106,120,12,c.success,"Price dropped"),t(144,128,48,16,c.ink,"$32",true),t(200,131,40,12,c.muted,"$45"),r(198,138,30,2,c.muted),
    r(144,152,128,28,c.accent,14),t(164,159,100,12,c.onAccent,"Move to cart",true)]);
  add("Product Compare Table","상품 비교표",()=>[...card(16,24,328,208),t(136,40,88,14,c.ink,"Lite",true),r(240,32,88,192,c.soft,g),t(256,40,64,14,c.accent,"Pro",true),
    ...each(["Battery","Weight","Waterproof","Warranty"],(n,i)=>{const y=76+i*40;return[r(32,y,296,2,c.line),
      t(32,y+14,88,12,c.muted,n),t(136,y+14,88,12,c.ink,["8 h","210 g","No","1 year"][i]),t(256,y+14,64,12,c.ink,["20 h","180 g","Yes","2 years"][i],true)];})]);
  add("Free Shipping Progress","무료배송 달성 바",()=>[...card(24,72,312,112),e(40,92,40,40,c.soft),r(48,106,18,14,c.accent,2),r(64,110,10,10,c.accent,2),
    t(96,94,224,14,c.ink,"Add $12 for free shipping",true),t(96,116,200,12,c.muted,"Cart total $38 of $50"),
    r(40,148,280,12,c.soft,6),r(40,148,212,12,c.success,6),e(308,144,20,20,c.line)]);
  add("Restock Alert Card","재입고 알림 신청",()=>[...card(40,32,280,200),r(60,52,56,56,c.soft,g),r(72,68,32,24,c.muted,4),
    t(132,56,168,14,c.ink,"Linen Jacket",true),r(132,80,88,24,c.danger,12),t(144,86,72,12,c.onAccent,"Sold out",true),
    t(60,128,240,12,c.muted,"We will notify you once."),r(60,152,240,2,c.line),...btn(60,172,240,"Notify me when back")]);
  add("Review Score Breakdown","평점 분포 요약",()=>[...card(16,40,328,180),t(36,68,80,24,c.ink,"4.6",true),t(36,108,80,12,c.muted,"out of 5"),
    t(36,132,88,12,c.muted,"318 reviews"),r(132,56,2,148,c.line),
    ...times(5,(i)=>[t(148,60+i*30,16,12,c.ink,String(5-i)),r(172,64+i*30,152,8,c.soft,4),r(172,64+i*30,[120,72,32,12,8][i],8,c.accent,4)])]);

  // travel
  add("Flight Search Box","항공권 검색",()=>[...card(24,16,312,228),r(40,32,132,56,c.soft,g),t(52,40,80,20,c.ink,"ICN",true),t(52,68,108,12,c.muted,"Seoul"),
    r(188,32,132,56,c.soft,g),t(200,40,80,20,c.ink,"NRT",true),t(200,68,108,12,c.muted,"Tokyo"),e(164,44,32,32,c.accent),t(172,52,20,12,c.onAccent,"<>",true),
    t(40,104,80,12,c.muted,"Depart"),t(40,122,120,14,c.ink,"May 12",true),t(200,104,80,12,c.muted,"Return"),t(200,122,120,14,c.ink,"May 19",true),
    r(40,148,280,2,c.line),t(40,162,200,13,c.ink,"2 adults, Economy"),...btn(40,192,280,"Search flights")]);
  add("Boarding Pass","탑승권",()=>[r(24,24,312,212,c.accent,16,s),r(24,72,312,164,c.bg,16),r(24,72,312,16,c.bg),t(40,40,200,14,c.onAccent,"Boarding pass",true),
    t(40,88,88,24,c.ink,"ICN",true),t(268,88,60,24,c.ink,"SFO",true),...dash(132,102,9),
    ...each(["Gate","Seat","Group"],(n,i)=>[t(40+i*104,132,72,12,c.muted,n),t(40+i*104,150,72,18,c.ink,["B12","24A","3"][i],true)]),
    e(16,172,16,16,c.bg),e(328,172,16,16,c.bg),...dash(40,179,23),
    ...times(28,(i)=>[r(68+i*8,192,i%3?3:5,32,c.ink)])]);
  add("Hotel Result Card","숙소 검색 결과",()=>[...card(16,48,328,164),r(17,49,111,162,c.soft,12),r(36,128,72,48,c.line,4),e(76,72,32,32,c.accent),
    t(144,64,184,14,c.ink,"Harbor View Hotel",true),t(144,88,160,12,c.muted,"0.4 km to center"),r(144,112,40,24,c.success,6),t(154,117,28,12,c.onAccent,"9.1",true),
    t(192,117,100,12,c.ink,"Superb"),t(144,152,160,12,c.success,"Free cancellation"),t(144,176,64,20,c.ink,"$124",true),t(216,182,80,12,c.muted,"per night")]);
  add("Seat Map Selector","좌석 배치도",()=>[...card(56,8,248,244),t(80,22,160,14,c.ink,"Choose a seat",true),
    ...times(20,(i)=>{const x=80+(i%4)*48+(i%4>1?16:0),y=56+Math.floor(i/4)*32;return[r(x,y,32,24,i===6?c.accent:[1,4,11,17].includes(i)?c.line:c.soft,6)];}),
    ...times(5,(i)=>[t(172,62+i*32,16,12,c.muted,String(i+11))]),
    r(80,224,12,12,c.soft,3),t(98,224,48,12,c.muted,"Open"),r(158,224,12,12,c.line,3),t(176,224,48,12,c.muted,"Taken"),r(236,224,12,12,c.accent,3),t(254,224,40,12,c.muted,"You")]);
  add("Trip Itinerary Days","여행 일정표",()=>[...card(16,16,328,228),t(32,30,200,16,c.ink,"Kyoto, 3 days",true),r(46,72,2,148,c.line),
    ...each(["Temple walk","Market lunch","River cruise"],(n,i)=>{const y=60+i*64;return[e(34,y+8,26,26,c.accent),t(43,y+14,16,12,c.onAccent,String(i+1),true),
      r(76,y,252,52,c.soft,g),t(88,y+9,160,13,c.ink,n,true),t(88,y+30,200,12,c.muted,["09:00, 2 hours","12:30, Nishiki","16:00, booked"][i])];})]);
  add("Guest Room Counter","인원 객실 선택",()=>[...card(48,16,264,228),
    ...each(["Adults","Children","Rooms"],(n,i)=>{const y=36+i*52;return[t(68,y+9,96,14,c.ink,n),e(196,y,32,32,c.soft),r(206,y+15,12,2,c.ink),
      t(244,y+8,24,16,c.ink,["2","1","1"][i],true),e(268,y,32,32,c.accent),r(278,y+15,12,2,c.onAccent),r(283,y+10,2,12,c.onAccent),r(68,y+42,224,2,c.line)];}),
    ...btn(68,192,224,"Apply guests")]);
  add("Fare Price Calendar","최저가 달력",()=>[...card(16,32,328,196),t(32,46,200,14,c.ink,"Lowest fares in June",true),
    ...times(10,(i)=>{const x=32+(i%5)*60,y=80+Math.floor(i/5)*68,best=i===3;return[r(x,y,56,60,best?c.success:c.soft,g),
      t(x+8,y+10,32,12,best?c.onAccent:c.muted,String(i+9)),t(x+8,y+34,44,13,best?c.onAccent:c.ink,"$"+[92,88,97,64,110,95,83,79,101,120][i],best)];})]);
  add("Rental Car Offer","렌터카 상품",()=>[...card(24,32,312,200),t(44,48,160,16,c.ink,"Compact SUV",true),t(44,72,160,12,c.muted,"or similar"),
    r(208,60,72,28,c.soft,12),r(188,80,128,32,c.accent,12),e(200,100,28,28,c.ink),e(276,100,28,28,c.ink),
    ...each(["5 seats","Auto","2 bags"],(n,i)=>[r(44+i*92,140,84,28,c.soft,14),t(58+i*92,148,64,12,c.ink,n)]),
    t(44,194,72,20,c.ink,"$46",true),t(100,200,56,12,c.muted,"a day"),...btn(208,184,108,"Reserve")]);

  // food
  add("Menu Dish Row","메뉴 항목",()=>[...card(16,56,328,148),t(32,72,160,16,c.ink,"Truffle Pasta",true),t(32,100,184,12,c.muted,"Cream, mushroom, parmesan"),
    t(32,128,80,14,c.ink,"$16.50",true),r(32,160,72,24,c.soft,12),t(46,166,52,12,c.accent,"Popular"),
    r(232,72,96,96,c.soft,12),e(248,88,64,64,c.line),e(264,104,32,32,c.accent),r(252,152,56,36,c.bg,18,s),t(264,162,40,13,c.accent,"Add",true)]);
  add("Pizza Topping Builder","토핑 고르기",()=>[...card(16,16,328,228),e(32,56,128,128,c.soft),e(44,68,104,104,c.line),
    ...each([[70,88],[110,96],[84,128],[116,136],[64,120]],([x,y])=>[e(x,y,16,16,c.danger)]),t(32,32,140,14,c.ink,"Build yours",true),
    ...each(["Basil","Olive","Pepper","Onion"],(n,i)=>[r(176,40+i*40,152,32,i<2?c.accent:c.soft,16),t(192,50+i*40,88,12,i<2?c.onAccent:c.ink,n),
      t(304,48+i*40,16,14,i<2?c.onAccent:c.muted,i<2?"-":"+",true)]),...btn(32,196,296,"Add pizza, $14")]);
  add("Floating Order Bar","주문 담기 바",()=>[r(16,96,328,64,c.accent,32,s),e(28,108,40,40,c.bg),t(43,120,20,14,c.accent,"3",true),
    t(84,110,144,14,c.onAccent,"View order",true),t(84,134,144,12,c.onAccent,"Green Bowl Kitchen"),t(264,120,64,16,c.onAccent,"$27.40",true)]);
  add("Restaurant Listing Card","음식점 카드",()=>[...card(48,16,264,228),r(49,17,262,112,c.soft,12),e(136,36,88,72,c.line),e(160,52,40,40,c.accent),
    r(64,92,104,24,c.ink,12),t(76,98,88,12,c.bg,"20-30 min",true),t(64,144,168,16,c.ink,"Noodle House",true),r(252,140,44,24,c.success,6),t(264,146,28,12,c.onAccent,"4.8",true),
    t(64,172,200,12,c.muted,"Ramen, Japanese, $$"),r(64,196,232,2,c.line),t(64,212,200,13,c.accent,"Free delivery over $15",true)]);
  add("Kitchen Ticket","주방 주문서",()=>[r(72,8,216,244,c.line,4,s),r(73,9,214,242,c.bg,3),r(73,9,214,44,c.ink),t(88,23,100,16,c.bg,"Table 7",true),t(232,25,48,12,c.bg,"08:42"),
    ...each(["2x Beef burger","1x Caesar salad","3x Lemonade"],(n,i)=>[r(88,68+i*40,20,20,i?c.line:c.success,4),t(120,71+i*40,152,13,i?c.ink:c.muted,n),...dash(88,96+i*40,15)]),
    t(88,184,176,12,c.danger,"No onion on burger",true),...btn(88,200,184,"Mark ready",c.success)]);
  add("Group Order Split","함께 주문 정산",()=>[...card(24,24,312,212),t(44,40,200,16,c.ink,"Group order",true),
    ...each(["Mina","Jun","Alex"],(n,i)=>{const y=72+i*44;return[e(44,y,32,32,[c.accent,c.success,c.danger][i]),t(55,y+9,16,12,c.onAccent,n[0],true),
      t(88,y+10,80,13,c.ink,n),r(176,y+12,[88,56,72][i],8,[c.accent,c.success,c.danger][i],4),t(280,y+10,44,13,c.ink,["$18","$11","$15"][i],true)];}),
    r(44,204,272,2,c.line),t(44,214,100,12,c.muted,"Total"),t(280,212,44,14,c.ink,"$44",true)]);
  add("Tip Amount Selector","팁 선택",()=>[...card(24,48,312,164),t(44,64,200,16,c.ink,"Tip your courier",true),t(44,90,240,12,c.muted,"100% goes to the courier"),
    ...times(4,(i)=>[r(44+i*70,120,62,56,i===1?c.accent:c.soft,12),t(58+i*70,130,46,14,i===1?c.onAccent:c.ink,["$1","$2","$4","Other"][i],true),
      t(58+i*70,154,40,12,i===1?c.onAccent:c.muted,["5%","10%","20%","Set"][i])]),t(44,188,200,12,c.success,"Thanks for tipping")]);

  // delivery
  add("Parcel Tracking Stepper","배송 단계 추적",()=>[...card(16,56,328,148),t(32,72,200,16,c.ink,"Arriving Friday",true),t(32,96,240,12,c.muted,"Order 4821 is in transit"),
    r(52,137,256,6,c.soft,3),r(52,137,171,6,c.accent,3),
    ...times(4,(i)=>[e(40+i*85,128,24,24,i<3?c.accent:c.line),t(32+i*85,168,60,12,i<3?c.ink:c.muted,["Paid","Packed","Shipped","Home"][i])])]);
  add("Courier Live Map","배달 위치 지도",()=>[r(16,8,328,244,c.soft,16),r(16,80,328,12,c.bg),r(16,152,328,12,c.bg),r(96,8,12,244,c.bg),r(248,8,12,244,c.bg),
    r(100,84,152,4,c.accent),r(100,84,4,76,c.accent),r(248,44,4,44,c.accent),e(86,142,32,32,c.accent),e(236,28,28,28,c.danger),
    r(32,184,296,56,c.bg,12,s),e(44,194,36,36,c.line),t(92,194,128,13,c.ink,"Sam is nearby",true),t(92,214,120,12,c.muted,"6 min away"),
    r(248,196,68,32,c.success,16),t(266,206,40,12,c.onAccent,"Call",true)]);
  add("Delivery Proof Photo","배송 완료 사진",()=>[...card(48,8,264,244),r(64,24,232,132,c.soft,g),r(152,56,56,88,c.line,4),r(120,104,64,40,c.accent,4),r(148,104,8,40,c.bg),
    e(64,168,28,28,c.success),t(72,174,16,14,c.onAccent,"v",true),t(104,170,180,14,c.ink,"Delivered",true),t(104,190,184,12,c.muted,"Left at front door, 14:05"),
    ...btn(64,204,232,"Report a problem",c.soft,c.danger)]);
  add("Pickup Locker Code","무인 보관함 코드",()=>[...card(40,24,280,212),t(60,40,200,16,c.ink,"Locker 14 pickup",true),t(60,64,220,12,c.muted,"Scan or type this code"),
    r(128,88,104,104,c.soft,g),...times(25,(i)=>[0,1,3,4,5,9,12,15,18,20,21,23].includes(i)?[r(140+(i%5)*16,100+Math.floor(i/5)*16,14,14,c.ink,2)]:[]),
    t(140,204,96,18,c.accent,"739 204",true)]);
  add("Delivery Slot Timeline","배송 시간대 선택",()=>[...card(24,16,312,228),t(44,32,200,16,c.ink,"Delivery window",true),
    ...each(["08 - 10","10 - 12","14 - 16","18 - 20"],(n,i)=>{const y=64+i*44;return[r(44,y,272,36,i===1?c.accent:c.line,g),r(45,y+1,270,34,i===1?c.soft:c.bg,7),
      e(56,y+10,16,16,i===1?c.accent:c.line),t(84,y+11,88,13,i?c.ink:c.muted,n),t(232,y+12,76,12,i===2?c.success:c.muted,["Full","$4.00","Free","$2.00"][i])];})]);
  add("Return Method Picker","반품 방법 선택",()=>[...card(16,40,328,180),t(32,56,240,16,c.ink,"How will you return it?",true),
    r(32,88,142,116,c.accent,12),r(34,90,138,112,c.soft,11),r(186,88,142,116,c.line,12),r(188,90,138,112,c.bg,11),
    r(48,106,32,24,c.accent,4),r(202,106,32,24,c.muted,4),e(206,126,10,10,c.ink),e(222,126,10,10,c.ink),
    t(48,144,116,13,c.ink,"Drop off",true),t(48,170,116,12,c.muted,"Free, any shop"),t(202,144,116,13,c.ink,"Home pickup",true),t(202,170,116,12,c.muted,"$3, tomorrow")]);

  // finance
  add("Account Balance Hero","계좌 잔액 카드",()=>[r(24,32,312,196,c.accent,24,s),t(48,52,160,13,c.onAccent,"Main account"),t(48,78,240,24,c.onAccent,"$12,480.50",true),
    t(48,116,200,12,c.onAccent,"+$320 this month"),
    ...each(["Send","Add","Swap"],(n,i)=>[r(48+i*92,152,80,56,c.bg,16),e(76+i*92,160,24,24,c.soft),t(68+i*92,188,52,12,c.ink,n,true)])]);
  add("Transaction Ledger","거래 내역",()=>[...card(16,16,328,228),t(32,30,160,16,c.ink,"Activity",true),
    ...each(["Grocery Mart","Salary","City Transit","Book Store"],(n,i)=>{const y=60+i*44;return[e(32,y,32,32,i===1?c.success:c.soft),
      t(43,y+9,16,12,i===1?c.onAccent:c.ink,n[0],true),t(76,y+2,144,13,c.ink,n),t(76,y+20,100,12,c.muted,["Today","Yesterday","Mon","Sun"][i]),
      t(252,y+10,80,13,i===1?c.success:c.ink,["-$42.10","+$2,400","-$2.75","-$18.00"][i],true)];})]);
  add("Money Transfer Keypad","송금 키패드",()=>[...card(72,4,216,252),t(156,16,96,24,c.ink,"$250",true),t(136,48,120,12,c.muted,"to Jordan"),
    ...times(12,(i)=>[r(88+(i%3)*64,68+Math.floor(i/3)*36,56,32,c.soft,g),t(110+(i%3)*64,76+Math.floor(i/3)*36,20,14,c.ink,["1","2","3","4","5","6","7","8","9",".","0","<"][i],true)]),
    r(88,214,184,32,c.accent,16),t(160,222,60,13,c.onAccent,"Send",true)]);
  add("Virtual Card Controls","가상 카드 관리",()=>[...card(16,8,328,244),r(48,24,264,128,c.ink,16),r(68,48,36,28,c.line,6),t(68,96,224,18,c.bg,"**** **** **** 4821",true),
    t(68,126,120,12,c.bg,"Virtual debit"),e(248,40,28,28,c.danger),e(264,40,28,28,c.accent),
    t(40,174,160,13,c.ink,"Freeze card"),r(276,168,44,24,c.line,12),e(279,171,18,18,c.bg),r(32,204,296,2,c.line),
    t(40,220,160,13,c.ink,"Online payments"),r(276,214,44,24,c.success,12),e(299,217,18,18,c.bg)]);
  add("Exchange Rate Converter","환율 계산기",()=>[...card(32,24,296,212),
    ...times(2,(i)=>{const y=44+i*84;return[r(52,y,256,68,c.soft,12),t(68,y+12,100,12,c.muted,i?"You get":"You pay"),
      t(68,y+34,120,20,c.ink,i?"920.40":"1,000",true),r(228,y+18,64,32,c.bg,16),t(244,y+28,40,12,c.ink,i?"EUR":"USD",true)];}),
    e(164,104,32,32,c.accent),t(174,112,16,14,c.onAccent,"v",true),t(52,210,240,12,c.muted,"1 USD = 0.9204 EUR, no fee")]);
  add("Stock Watchlist Spark","관심 종목 시세",()=>[...card(16,32,328,196),
    ...each(["ACME","NOVA","ORBT"],(n,i)=>{const y=48+i*60,tone=i===1?c.danger:c.success;return[t(32,y+6,64,14,c.ink,n,true),t(32,y+28,72,12,c.muted,["Tools","Energy","Space"][i]),
      ...times(8,(k)=>{const h=i===1?36-k*4:8+k*4;return[r(120+k*12,y+44-h,6,h,tone,2)];}),
      t(248,y+6,76,14,c.ink,["$182.40","$64.15","$301.90"][i],true),r(260,y+28,60,20,tone,10),t(270,y+32,48,12,c.onAccent,["+2.4%","-1.8%","+0.9%"][i])];})]);
  add("Loan Repayment Planner","대출 상환 계산",()=>[...card(24,16,312,228),t(44,32,200,16,c.ink,"Loan estimate",true),
    t(44,66,100,12,c.muted,"Amount"),t(244,64,76,14,c.ink,"$8,000",true),r(44,90,272,6,c.soft,3),r(44,90,128,6,c.accent,3),e(162,83,20,20,c.accent),
    t(44,116,100,12,c.muted,"Term"),t(236,114,84,14,c.ink,"24 months",true),r(44,140,272,6,c.soft,3),r(44,140,180,6,c.accent,3),e(214,133,20,20,c.accent),
    r(44,168,272,60,c.soft,12),t(60,180,120,12,c.muted,"Monthly payment"),t(60,200,100,20,c.ink,"$362",true),t(232,204,72,12,c.muted,"6.9% APR")]);
  add("Bill Due Reminder","청구 납부 알림",()=>[...card(16,64,328,132),r(17,65,8,130,c.danger,4),t(44,80,160,14,c.ink,"Electric bill",true),t(44,104,160,12,c.danger,"Due in 2 days"),
    t(260,80,68,18,c.ink,"$74.20",true),...btn(44,136,132,"Pay now"),...btn(188,136,132,"Schedule",c.soft,c.ink)]);

  // coupons
  add("Clip Coupon Stack","쿠폰함 겹침",()=>[r(56,40,248,104,c.line,16),r(44,64,272,112,c.soft,16),r(32,92,296,128,c.bg,16,s),
    t(52,112,120,24,c.accent,"30% OFF",true),t(52,152,160,13,c.ink,"Any first order",true),t(52,182,160,12,c.muted,"Ends Sunday"),
    ...times(9,(i)=>[r(236,100+i*13,2,6,c.line)]),r(252,140,60,32,c.accent,16),t(268,150,36,12,c.onAccent,"Get",true)]);
  add("Promo Code Entry","할인 코드 적용",()=>[...card(24,56,312,148),t(44,72,200,14,c.ink,"Have a promo code?",true),r(44,100,188,40,c.soft,g),t(60,112,156,14,c.ink,"SPRING15"),
    ...btn(240,100,76,"Apply"),r(44,156,272,32,c.success,g),t(60,166,180,12,c.onAccent,"Code applied: -$6.00",true),t(292,165,16,14,c.onAccent,"x")]);
  add("Stamp Loyalty Card","스탬프 적립 카드",()=>[...card(32,40,296,180),t(52,56,180,16,c.ink,"Coffee stamps",true),t(268,58,44,13,c.muted,"6/10"),
    ...times(10,(i)=>{const x=52+(i%5)*54,y=88+Math.floor(i/5)*48;return[e(x,y,40,40,i<6?c.accent:i===9?c.success:c.soft),
      t(x+13,y+13,24,12,i<6||i===9?c.onAccent:c.muted,i===9?"F":String(i+1),true)];}),t(52,192,240,12,c.muted,"4 more for a free drink")]);
  add("Flash Sale Countdown","타임세일 카운트다운",()=>[r(16,48,328,164,c.danger,16,s),t(40,66,200,20,c.onAccent,"Flash sale",true),t(40,96,240,13,c.onAccent,"Up to 60% off ends in"),
    ...times(3,(i)=>[r(40+i*76,128,60,60,c.bg,g),t(56+i*76,136,36,20,c.ink,["02","14","39"][i],true),t(56+i*76,166,40,12,c.muted,["hrs","min","sec"][i])]),
    r(276,128,52,60,c.ink,g),t(286,150,36,13,c.bg,"Shop",true)]);

  // fitness and health
  add("Activity Rings Summary","활동 링 요약",()=>[...card(16,40,328,180),
    e(36,64,128,128,c.danger),e(48,76,104,104,c.bg),e(56,84,88,88,c.success),e(68,96,64,64,c.bg),e(76,104,48,48,c.accent),e(88,116,24,24,c.bg),
    ...each(["Move","Exercise","Stand"],(n,i)=>[t(188,66+i*46,120,12,[c.danger,c.success,c.accent][i],n,true),t(188,84+i*46,136,16,c.ink,["420 / 600 kcal","24 / 30 min","9 / 12 h"][i],true)])]);
  add("Workout Interval Timer","운동 인터벌 타이머",()=>[r(48,8,264,244,c.ink,24),t(132,28,120,14,c.bg,"Round 3 of 8",true),
    e(112,56,136,136,c.accent),e(124,68,112,112,c.ink),t(152,112,72,24,c.bg,"00:28",true),
    ...times(8,(i)=>[r(76+i*27,204,20,6,i<3?c.accent:c.muted,3)]),t(144,224,96,13,c.bg,"Next: Rest")]);
  add("Exercise Set Logger","세트 기록표",()=>[...card(24,16,312,228),t(44,32,200,16,c.ink,"Bench press",true),
    t(44,62,40,12,c.muted,"Set"),t(116,62,40,12,c.muted,"kg"),t(188,62,48,12,c.muted,"Reps"),
    ...times(3,(i)=>{const y=82+i*38;return[r(36,y,288,32,i<2?c.soft:c.bg,g),t(48,y+10,24,13,c.ink,String(i+1)),t(116,y+10,40,13,c.ink,["40","50","55"][i]),
      t(192,y+10,32,13,c.ink,["12","10","8"][i]),r(286,y+6,20,20,i<2?c.success:c.line,4)];}),...btn(44,194,272,"Add set",c.soft,c.accent)]);
  add("Water Intake Tracker","수분 섭취 기록",()=>[...card(48,24,264,212),t(68,40,160,16,c.ink,"Hydration",true),t(68,64,200,13,c.muted,"1.25 of 2.0 liters"),
    ...times(8,(i)=>{const x=68+(i%4)*58,y=92+Math.floor(i/4)*52;return[r(x,y,40,44,c.line,g),r(x+2,y+2,36,40,i<5?c.accent:c.bg,6)];}),...btn(68,196,224,"Log 250 ml")]);
  add("Medication Schedule","복약 일정",()=>[...card(16,24,328,212),t(32,40,200,16,c.ink,"Doses today",true),
    ...each(["Vitamin D","Iron","Allergy pill"],(n,i)=>{const y=72+i*52;return[t(32,y+14,48,12,c.muted,["08:00","13:00","21:00"][i]),r(92,y,236,44,c.soft,22),
      r(104,y+15,28,14,c.accent,7),r(118,y+15,14,14,c.line,7),t(144,y+14,100,13,c.ink,n),r(256,y+8,64,28,i?c.bg:c.success,14),t(272,y+16,44,12,i?c.accent:c.onAccent,i?"Take":"Done",true)];})]);

  // education
  add("Course Progress Card","강의 진도 카드",()=>[...card(56,16,248,228),r(57,17,246,96,c.accent,12),t(76,36,180,18,c.onAccent,"Design Basics",true),t(76,64,160,12,c.onAccent,"12 lessons"),
    e(244,76,44,44,c.bg),t(260,90,20,14,c.accent,">",true),t(76,132,180,13,c.ink,"Lesson 8: Contrast",true),r(76,160,208,8,c.soft,4),r(76,160,139,8,c.success,4),
    t(76,176,140,12,c.muted,"67% complete"),...btn(76,196,208,"Continue")]);
  add("Quiz Answer Feedback","퀴즈 정답 해설",()=>[...card(24,8,312,244),t(44,24,120,12,c.muted,"Question 4 / 10"),t(44,44,260,16,c.ink,"What is 7 x 8?",true),
    ...each(["54","56","64"],(n,i)=>{const y=76+i*40;return[r(44,y,272,32,i===1?c.success:i===0?c.danger:c.soft,g),t(60,y+9,80,13,i<2?c.onAccent:c.ink,n),
      ...(i<2?[t(236,y+10,72,12,c.onAccent,i?"Correct":"Yours",true)]:[])];}),r(44,200,272,36,c.soft,g),t(56,212,240,12,c.ink,"7 x 8 is 7 x 7 plus 7")]);
  add("Flashcard Review","플래시카드 복습",()=>[r(72,16,216,32,c.line,12),r(56,28,248,32,c.soft,12),r(40,40,280,152,c.bg,16,s),
    t(60,56,100,12,c.muted,"Spanish"),t(132,100,140,24,c.ink,"la nube",true),t(128,148,140,12,c.accent,"Tap to flip"),
    ...each(["Again","Good","Easy"],(n,i)=>[r(40+i*96,208,88,40,[c.danger,c.accent,c.success][i],20),t(66+i*96,221,48,13,c.onAccent,n,true)])]);
  add("Class Weekly Timetable","주간 시간표",()=>[...card(8,16,344,228),
    ...times(5,(i)=>[t(60+i*56,30,40,12,c.muted,["Mon","Tue","Wed","Thu","Fri"][i],true)]),
    ...times(4,(i)=>[t(16,62+i*46,32,12,c.muted,String(9+i)),r(48,52+i*46,296,2,c.line)]),
    ...each([[0,0,2,"Math"],[1,1,1,"Art"],[2,0,1,"Bio"],[2,2,2,"Lab"],[3,1,2,"Code"],[4,3,1,"Gym"]],([d,h,n,label],i)=>[
      r(56+d*56,58+h*46,52,n*46-8,[c.accent,c.success,c.danger][i%3],6),t(62+d*56,66+h*46,44,12,c.onAccent,label,true)])]);
}
