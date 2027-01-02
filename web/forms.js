function formsPack({add,r,t,e,c,g,s}){
  const range=(n)=>Array.from({length:n},(_,i)=>i);
  const card=(x,y,w,h)=>[r(x,y,w,h,c.line,13,s),r(x+1,y+1,w-2,h-2,c.bg,12)];
  const box=(x,y,w,h,color=c.line)=>[r(x,y,w,h,color,9),r(x+1,y+1,w-2,h-2,c.bg,8)];
  const btn=(x,y,w,label,fill=c.accent,ink=c.onAccent)=>[r(x,y,w,40,fill,8),t(x+16,y+12,w-24,14,ink,label,true)];

  add("Split Action Button","분할 버튼",()=>[
    ...btn(80,104,152,"Publish now"),r(233,104,40,40,c.accent,8),t(247,115,20,14,c.onAccent,"v",true),
    ...card(120,152,153,72),t(136,166,120,13,c.ink,"Schedule"),t(136,196,120,13,c.ink,"Save draft")]);
  add("Floating Speed Dial","플로팅 빠른 실행",()=>[
    ...range(3).flatMap((i)=>[t(150,38+i*56,120,13,c.ink,["New note","Upload","Invite"][i]),
      e(284,28+i*56,40,40,c.soft),t(298,40+i*56,20,14,c.accent,["N","U","I"][i],true)]),
    e(276,196,56,56,c.accent),r(294,222,20,4,c.onAccent,2),r(302,214,4,20,c.onAccent,2)]);
  add("Hold To Confirm Button","길게 눌러 확인",()=>[
    t(80,64,220,18,c.ink,"Delete workspace?",true),r(80,112,200,48,c.soft,24),r(80,112,200,48,c.danger,24),r(92,166,128,3,c.danger,1),
    t(120,128,140,14,c.onAccent,"Hold to delete",true),t(104,176,180,12,c.muted,"Release to cancel")]);
  add("Icon Toolbar","아이콘 도구 모음",()=>[
    ...card(48,104,264,56),r(56,112,40,40,c.soft,8),
    ...range(5).map((i)=>t(70+i*50,123,24,16,i?c.muted:c.accent,["B","I","U","#","@"][i],true)),
    r(196,116,2,32,c.line),
    r(120,64,120,28,c.ink,6),t(132,71,104,12,c.bg,"Bold (Ctrl+B)")]);
  add("Copy Code Field","복사 코드 필드",()=>[
    t(40,72,200,14,c.ink,"Referral code",true),...box(40,96,280,48,c.accent),
    t(56,112,160,16,c.ink,"SAVE-2048-GO",true),...btn(232,100,84,"Copy"),
    e(40,162,16,16,c.success),t(64,163,200,12,c.success,"Copied to clipboard")]);
  add("Social Sign In Stack","소셜 로그인 묶음",()=>[
    t(64,32,240,20,c.ink,"Welcome back",true),
    ...range(3).flatMap((i)=>[...box(64,72+i*56,232,44),e(80,84+i*56,20,20,[c.danger,c.ink,c.accent][i]),
      t(112,87+i*56,176,13,c.ink,["Continue with Orbit","Continue with Nova","Continue with Pixel"][i])])]);
  add("Email Password Login","이메일 로그인 카드",()=>[
    ...card(56,8,248,244),t(80,28,190,20,c.ink,"Sign in",true),
    t(80,64,180,12,c.muted,"Email"),...box(80,82,200,36),t(92,94,176,12,c.ink,"Enter your email"),
    t(80,128,90,12,c.muted,"Password"),t(212,128,80,12,c.accent,"Forgot?"),
    ...box(80,146,200,36),t(92,158,120,12,c.ink,"********"),...btn(80,196,200,"Sign in to account")]);
  add("One Time Passcode","인증 코드 입력",()=>[
    t(56,48,260,20,c.ink,"Check your phone",true),t(56,80,260,13,c.muted,"Enter the 6-digit code"),
    ...range(6).flatMap((i)=>box(52+i*44,120,36,48,i===3?c.accent:c.line)),
    ...range(3).map((i)=>t(65+i*44,135,16,18,c.ink,["4","9","2"][i],true)),
    r(196,132,2,24,c.accent),t(104,196,180,13,c.accent,"Resend in 0:28")]);
  add("Passkey Prompt","패스키 로그인",()=>[
    ...card(72,16,216,228),e(148,36,64,64,c.soft),e(164,52,20,20,c.accent),r(180,60,24,6,c.accent,3),r(196,62,6,14,c.accent,2),
    t(112,116,152,18,c.ink,"Use passkey",true),t(100,146,168,12,c.muted,"Touch your sensor"),
    ...btn(96,176,168,"Continue"),t(128,224,120,12,c.accent,"Other options")]);
  add("Magic Link Sent","매직 링크 전송 안내",()=>[
    ...card(48,24,264,212),...box(148,44,64,44,c.accent),r(156,60,48,2,c.accent),e(198,36,24,24,c.success),
    t(112,108,180,18,c.ink,"Check your inbox",true),t(88,142,200,12,c.muted,"Sign-in link sent"),
    ...btn(112,176,136,"Open mail")]);
  add("Account Switcher","계정 전환 목록",()=>[
    ...card(64,24,232,212),
    ...range(3).flatMap((i)=>[r(72,32+i*56,216,48,i?c.bg:c.soft,8),e(84,40+i*56,32,32,[c.accent,c.success,c.danger][i]),
      t(128,42+i*56,128,13,c.ink,["Ava Park","Ben Cole","Cleo Ray"][i],true),t(128,60+i*56,128,12,c.muted,["Personal","Studio","School"][i])]),
    e(264,50,12,12,c.accent),r(80,202,200,2,c.line),t(128,214,140,12,c.accent,"+ Add account")]);
  add("Password Strength Meter","비밀번호 강도",()=>[
    t(56,48,200,14,c.ink,"New password",true),...box(56,72,248,44,c.accent),t(72,86,160,14,c.ink,"**********"),
    ...range(4).map((i)=>r(56+i*64,128,56,6,i<3?c.success:c.line,3)),t(56,144,200,12,c.success,"Strong password"),
    ...range(3).flatMap((i)=>[e(56,172+i*24,12,12,i<2?c.success:c.line),
      t(80,171+i*24,220,12,c.muted,["At least 10 characters","One number","One symbol"][i])])]);
  add("Floating Label Input","플로팅 라벨 입력",()=>[
    ...box(48,104,264,56,c.accent),r(60,96,88,16,c.bg),t(68,97,76,12,c.accent,"Full name"),
    t(64,124,200,16,c.ink,"Jordan Lee"),r(154,122,2,20,c.accent),t(64,168,200,12,c.muted,"As shown on your ID")]);
  add("Inline Validation Error","입력 오류 안내",()=>[
    t(48,72,180,14,c.ink,"Work email",true),...box(48,96,264,48,c.danger),t(64,112,200,14,c.ink,"Incomplete address"),
    e(280,110,20,20,c.danger),t(288,113,8,12,c.onAccent,"!",true),t(48,156,260,12,c.danger,"Add a domain such as .com")]);
  add("Tag Token Input","태그 입력",()=>[
    t(32,64,200,14,c.ink,"Skills",true),...box(32,88,296,96),
    ...range(3).flatMap((i)=>[r(44+i*92,100,84,28,c.soft,14),t(54+i*92,107,50,12,c.ink,["Design","Motion","Code"][i]),t(110+i*92,107,12,12,c.muted,"x")]),
    r(44,148,2,20,c.accent),t(52,151,180,12,c.muted,"Add a skill...")]);
  add("Counted Textarea","글자 수 입력란",()=>[
    t(40,40,200,14,c.ink,"Short bio",true),...box(40,64,280,136),
    t(56,80,248,13,c.ink,"I build calm interfaces"),t(56,102,248,13,c.ink,"for busy teams."),
    r(298,184,12,2,c.muted),r(304,178,6,2,c.muted),t(248,212,72,12,c.muted,"38 / 160")]);
  add("Currency Amount Field","통화 금액 입력",()=>[
    t(48,56,180,14,c.ink,"You send",true),...box(48,80,264,64),t(64,100,160,22,c.ink,"1,250.00",true),
    r(232,88,72,48,c.soft,8),t(246,106,48,13,c.ink,"USD v",true),
    ...range(3).flatMap((i)=>[r(48+i*92,160,80,32,c.soft,16),t(68+i*92,169,56,12,c.accent,["+ 50","+ 100","+ 500"][i])])]);
  add("Phone Country Field","국가 코드 전화 입력",()=>[
    t(40,80,200,14,c.ink,"Mobile number",true),...box(40,104,80,48),r(52,121,20,14,c.accent,2),t(78,121,36,12,c.ink,"+82"),
    ...box(128,104,192,48,c.accent),t(144,120,160,14,c.ink,"10 2345 6789"),t(40,166,260,12,c.muted,"We will text a code")]);
  add("Payment Card Form","결제 카드 입력",()=>[
    t(40,24,200,18,c.ink,"Card details",true),...box(40,60,280,48),t(56,76,200,14,c.ink,"4242 4242 4242 4242"),
    e(268,74,20,20,c.danger),e(282,74,20,20,c.accent),...box(40,116,136,48),t(56,132,100,14,c.muted,"MM / YY"),
    ...box(184,116,136,48),t(200,132,100,14,c.muted,"CVC"),...btn(40,188,280,"Pay $48.00 securely")]);
  add("Signature Pad","서명 패드",()=>[
    t(32,32,200,14,c.ink,"Your signature",true),t(284,32,52,12,c.accent,"Clear"),...box(32,56,296,160),
    r(56,176,248,2,c.line),...range(14).map((i)=>e(96+i*10,[140,120,104,124,148,136,116,128,146,138,126,134,140,132][i],12,6,c.ink)),
    t(56,188,140,12,c.muted,"Sign above")]);
  add("File Drop Zone","파일 드롭 영역",()=>[
    r(40,32,280,196,c.accent,16),r(42,34,276,192,c.soft,14),e(152,52,56,56,c.bg),
    r(178,68,4,26,c.accent,2),r(170,70,20,4,c.accent,2),t(100,124,200,16,c.ink,"Drop files here",true),
    t(100,150,200,12,c.muted,"PNG or PDF up to 10 MB"),...btn(116,174,128,"Browse files")]);
  add("Toggle Settings List","토글 설정 목록",()=>[
    ...card(40,32,280,196),
    ...range(3).flatMap((i)=>[t(60,56+i*60,160,14,c.ink,["Wi-Fi sync","Dark mode","Autoplay"][i]),
      r(252,50+i*60,48,28,i<2?c.accent:c.line,14),e(i<2?275:255,53+i*60,22,22,c.bg)])]);
  add("Checkbox Tree","계층 체크박스",()=>[
    t(56,32,200,16,c.ink,"Permissions",true),r(56,68,20,20,c.accent,5),r(61,77,10,2,c.onAccent),t(88,71,160,13,c.ink,"All content"),
    r(65,92,2,112,c.line),...range(3).flatMap((i)=>[r(66,117+i*40,20,2,c.line),...box(88,108+i*40,20,20,i<2?c.accent:c.line),
      ...(i<2?[r(93,113+i*40,10,10,c.accent,2)]:[]),t(120,111+i*40,180,13,c.ink,["Read posts","Edit posts","Delete posts"][i])])]);
  add("Radio Plan Cards","요금제 선택 카드",()=>[
    ...range(3).flatMap((i)=>[...box(16+i*112,48,104,164,i===1?c.accent:c.line),e(32+i*112,64,18,18,i===1?c.accent:c.line),e(36+i*112,68,10,10,c.bg),
      t(32+i*112,100,76,14,c.ink,["Free","Plus","Team"][i],true),t(32+i*112,128,76,22,c.ink,["$0","$9","$29"][i],true),
      t(32+i*112,170,76,12,c.muted,["1 user","5 users","20 users"][i])])]);
  add("Segmented Control","세그먼트 컨트롤",()=>[
    t(48,72,200,16,c.ink,"Billing cycle",true),r(48,104,264,48,c.soft,12),r(136,108,88,40,c.bg,9,s),
    t(68,121,56,13,c.muted,"Weekly"),t(152,121,64,13,c.ink,"Monthly",true),t(248,121,52,13,c.muted,"Yearly"),
    t(104,172,180,12,c.success,"Save 12% each month")]);
  add("Quantity Stepper","수량 스테퍼",()=>[
    ...card(32,80,296,100),r(48,96,68,68,c.soft,12),t(128,104,160,14,c.ink,"Ceramic mug",true),t(128,128,60,12,c.muted,"$18"),
    ...box(196,128,116,40),t(212,139,16,16,c.muted,"-"),t(249,139,20,16,c.ink,"2",true),t(286,139,16,16,c.accent,"+",true)]);
  add("Single Value Slider","음량 슬라이더",()=>[
    t(48,72,120,16,c.ink,"Brightness",true),t(268,72,48,16,c.accent,"70%",true),r(48,128,264,8,c.line,4),r(48,128,184,8,c.accent,4),
    e(218,118,28,28,c.accent),e(225,125,14,14,c.bg),t(48,156,48,12,c.muted,"Dim"),t(272,156,48,12,c.muted,"Max")]);
  add("Range Price Slider","가격 범위 필터",()=>[
    t(40,32,200,16,c.ink,"Price range",true),
    ...range(14).map((i)=>{const h=[16,24,40,56,72,64,88,76,52,60,36,28,20,12][i];return r(48+i*19,160-h,14,h,i>2&&i<10?c.accent:c.soft,3);}),
    r(48,168,264,4,c.line,2),r(105,168,133,4,c.accent,2),e(95,160,20,20,c.accent),e(228,160,20,20,c.accent),
    ...box(40,200,112,40),t(56,213,80,13,c.ink,"$ 45"),...box(208,200,112,40),t(224,213,80,13,c.ink,"$ 180")]);
  add("Star Rating Review","별점 리뷰",()=>[
    ...card(40,32,280,196),t(92,52,200,16,c.ink,"Rate your stay",true),
    ...range(5).map((i)=>t(92+i*36,86,28,24,i<4?c.accent:c.line,"★")),
    ...box(56,128,248,40),t(72,141,200,12,c.muted,"Tell us more..."),...btn(104,176,152,"Send review")]);
  add("Color Swatch Picker","색상 견본 선택",()=>[
    t(56,56,200,16,c.ink,"Accent color",true),
    ...range(8).flatMap((i)=>{const x=56+(i%4)*68,y=96+Math.floor(i/4)*60;const color=[c.accent,c.success,c.danger,c.ink,c.muted,c.soft,c.line,c.accent][i];
      return [...(i===1?[e(x-4,y-4,52,52,c.ink),e(x-2,y-2,48,48,c.bg)]:[]),e(x,y,44,44,color)];}),
    t(56,216,200,12,c.muted,"Selected: Meadow")]);
  add("Dropdown Select Menu","드롭다운 선택",()=>[
    t(64,24,200,14,c.ink,"Assignee",true),...box(64,48,232,44,c.accent),t(80,63,160,13,c.ink,"Choose a person"),t(268,63,16,13,c.muted,"^"),
    ...card(64,100,232,144),r(72,108,216,40,c.soft,8),
    ...range(3).flatMap((i)=>[e(84,116+i*44,24,24,[c.accent,c.success,c.danger][i]),t(120,121+i*44,140,13,c.ink,["Noa Kim","Eli Fox","Ivy Chen"][i])])]);
  add("Command Search Palette","명령 검색창",()=>[
    ...card(32,16,296,228),e(52,36,14,14,c.muted),e(55,39,8,8,c.bg),t(80,36,180,14,c.ink,"new"),r(108,34,2,18,c.accent),r(33,64,294,2,c.line),
    t(52,80,120,12,c.muted,"Actions"),r(44,100,272,40,c.soft,8),
    ...range(3).flatMap((i)=>[t(60,113+i*44,160,13,c.ink,["New project","New folder","New teammate"][i]),t(268,113+i*44,40,12,c.muted,["N P","N F","N T"][i])])]);
  add("Month Date Picker","월간 달력",()=>[
    ...card(56,8,248,244),t(76,24,120,14,c.ink,"March 2027",true),t(244,24,44,14,c.muted,"<  >"),
    ...range(7).map((i)=>t(76+i*31,52,16,12,c.muted,["S","M","T","W","T","F","S"][i])),
    e(96,136,28,28,c.accent),
    ...range(31).map((i)=>{const n=i+1;return t(72+((i+1)%7)*31,80+Math.floor((i+1)/7)*32,22,12,n===15?c.onAccent:c.ink,String(n));})]);
  add("Date Range Calendar","기간 선택 달력",()=>[
    t(32,32,200,16,c.ink,"Trip dates",true),t(32,64,280,12,c.muted,"June 8 to June 17"),
    r(84,104,224,32,c.soft,16),r(40,144,164,32,c.soft,16),e(84,104,32,32,c.accent),e(172,144,32,32,c.accent),
    ...range(14).map((i)=>t(48+(i%7)*44,113+Math.floor(i/7)*40,24,12,i===1||i===10?c.onAccent:c.ink,String(i+7))),
    ...btn(200,200,128,"Apply dates")]);
  add("Wheel Time Picker","휠 시간 선택",()=>[
    ...card(72,16,216,228),t(136,32,120,14,c.ink,"Set alarm",true),r(88,112,184,40,c.soft,10),
    ...range(3).flatMap((i)=>[t(112,80+i*44,32,i===1?22:14,i===1?c.ink:c.muted,["06","07","08"][i],i===1),
      t(176,80+i*44,32,i===1?22:14,i===1?c.ink:c.muted,["25","30","35"][i],i===1)]),
    t(228,122,32,14,c.accent,"AM",true),...btn(112,196,136,"Save time")]);
  add("Booking Time Slots","예약 시간 선택",()=>[
    t(32,24,240,16,c.ink,"Thursday, May 6",true),
    ...range(9).flatMap((i)=>{const x=32+(i%3)*102,y=64+Math.floor(i/3)*52;return [...box(x,y,92,40,i===7?c.line:c.accent),
      ...(i===4?[r(x,y,92,40,c.accent,9)]:[]),t(x+24,y+13,56,13,i===4?c.onAccent:i===7?c.muted:c.ink,["9:00","9:30","10:00","10:30","11:00","13:00","14:30","15:00","16:30"][i])];}),
    t(32,228,240,12,c.muted,"Times shown in your zone")]);
  add("Filter Chip Bar","필터 칩 바",()=>[
    t(24,72,200,16,c.ink,"Browse recipes",true),
    ...range(4).flatMap((i)=>[r(24+i*80,108,72,36,i%2?c.soft:c.accent,18),t(36+i*80,119,56,12,i%2?c.ink:c.onAccent,["Vegan","Quick","Spicy","Sweet"][i])]),
    t(24,164,140,12,c.muted,"24 results"),t(264,164,72,12,c.accent,"Clear all")]);
  add("Faceted Filter Panel","다중 조건 필터 패널",()=>[
    ...card(72,8,216,244),t(92,24,100,16,c.ink,"Filters",true),t(228,26,44,12,c.accent,"Reset"),t(92,56,120,12,c.muted,"Category"),
    ...range(4).flatMap((i)=>[...box(92,78+i*28,18,18,i<2?c.accent:c.line),...(i<2?[r(96,82+i*28,10,10,c.accent,2)]:[]),
      t(120,81+i*28,100,12,c.ink,["Chairs","Tables","Lamps","Rugs"][i]),t(248,81+i*28,28,12,c.muted,["12","8","5","3"][i])]),
    ...btn(92,198,176,"Show 20 items")]);
  add("Sort Popover","정렬 팝오버",()=>[
    ...box(200,24,128,40),t(216,37,100,13,c.ink,"Sort: Newest"),...card(128,76,200,168),
    ...range(4).flatMap((i)=>[r(136,84+i*40,184,32,i?c.bg:c.soft,6),t(148,94+i*40,130,13,i?c.ink:c.accent,["Newest first","Most popular","Lowest price","Top rated"][i])]),
    e(298,95,10,10,c.accent)]);
  add("Banner Alert With Action","업데이트 배너",()=>[
    r(16,96,328,72,c.soft,12),r(16,96,6,72,c.accent,3),e(36,120,24,24,c.accent),t(45,125,8,12,c.onAccent,"i",true),
    t(72,112,150,14,c.ink,"Update ready",true),t(72,138,150,12,c.muted,"Restart to apply"),...btn(236,112,92,"Restart")]);
  add("Destructive Confirm Dialog","삭제 확인 대화상자",()=>[
    ...card(48,32,264,196),e(72,52,40,40,c.soft),t(88,64,10,16,c.danger,"!",true),
    t(72,108,200,16,c.ink,"Delete 3 files?",true),t(72,136,220,12,c.muted,"This cannot be undone."),
    ...box(72,172,100,40),t(100,185,60,13,c.ink,"Cancel"),...btn(184,172,104,"Delete",c.danger)]);
  add("Notification Feed","알림 목록",()=>[
    ...card(32,16,296,228),t(52,32,160,16,c.ink,"Notifications",true),e(276,28,28,28,c.danger),t(286,36,12,12,c.onAccent,"3",true),
    ...range(3).flatMap((i)=>[e(52,70+i*56,32,32,[c.accent,c.success,c.muted][i]),t(96,70+i*56,190,13,c.ink,["Mia replied","Build passed","Invoice sent"][i],true),
      t(96,90+i*56,190,12,c.muted,["2 minutes ago","1 hour ago","Yesterday"][i]),e(300,80+i*56,8,8,i<2?c.accent:c.line)])]);
  add("Undo Snackbar","실행 취소 스낵바",()=>[
    ...card(40,48,280,64),t(60,73,200,13,c.muted,"Inbox is now empty"),
    r(24,176,312,52,c.ink,10,s),t(44,195,180,13,c.bg,"Conversation archived"),t(268,195,52,13,c.accent,"UNDO",true),r(32,222,200,3,c.accent,1)]);
  add("Stacked Toasts","겹친 토스트",()=>[
    r(112,56,216,56,c.line,12),r(100,72,240,56,c.soft,12,s),...card(88,92,264,76),
    e(104,108,28,28,c.success),t(112,115,14,12,c.onAccent,"✓",true),t(144,108,170,14,c.ink,"Changes saved",true),
    t(144,134,170,12,c.muted,"Synced just now"),t(328,104,12,12,c.muted,"x")]);
  add("Upload Progress Toast","업로드 진행 토스트",()=>[
    ...card(56,128,288,112),r(72,146,36,44,c.soft,6),t(120,148,150,13,c.ink,"holiday.mov",true),t(120,170,150,12,c.muted,"42 of 64 MB"),
    t(304,148,28,12,c.muted,"x"),r(72,204,256,8,c.line,4),r(72,204,168,8,c.accent,4),t(72,220,140,12,c.accent,"65% uploading")]);
  add("Circular Progress Ring","원형 진행률",()=>[
    e(112,32,136,136,c.line),...range(18).map((i)=>e(Math.round(174+62*Math.sin(i*Math.PI/12)),Math.round(94-62*Math.cos(i*Math.PI/12)),12,12,c.accent)),
    e(126,46,108,108,c.bg),t(154,87,64,22,c.ink,"75%",true),t(120,188,160,14,c.ink,"Storage setup"),t(128,214,140,12,c.muted,"3 of 4 complete")]);
  add("Wizard Step Indicator","단계 진행 표시",()=>[
    r(64,72,116,4,c.accent),r(180,72,116,4,c.line),
    ...range(3).flatMap((i)=>[e(48+i*116,58,32,32,i<2?c.accent:c.line),t(59+i*116,68,12,12,i<2?c.onAccent:c.muted,["✓","2","3"][i],true),
      t(40+i*116,102,72,12,i===1?c.ink:c.muted,["Account","Profile","Finish"][i])]),
    ...card(48,136,264,100),t(68,154,200,14,c.ink,"Tell us about you",true),...btn(196,184,100,"Next")]);
  add("Skeleton Loading Form","스켈레톤 로딩",()=>[
    ...card(48,16,264,228),e(72,36,48,48,c.soft),r(136,44,128,12,c.line,6),r(136,66,88,10,c.soft,5),
    ...range(2).flatMap((i)=>[r(72,108+i*56,64,8,c.line,4),r(72,124+i*56,216,28,c.soft,8)]),r(184,212,104,20,c.line,10)]);
  add("Dual List Transfer","양방향 목록 이동",()=>[
    t(24,24,120,14,c.ink,"Available",true),t(216,24,120,14,c.ink,"Selected",true),...box(24,48,128,184),...box(208,48,128,184,c.accent),
    r(32,60,112,32,c.soft,6),...range(3).map((i)=>t(44,69+i*40,100,13,c.ink,["Sales","Legal","Support"][i])),
    ...range(2).map((i)=>t(228,69+i*40,96,13,c.ink,["Design","Finance"][i])),
    e(164,96,32,32,c.accent),t(175,104,12,14,c.onAccent,">",true),...box(164,144,32,32),t(175,152,12,14,c.muted,"<")]);
  add("Segmented Export Progress","구간별 내보내기 진행",()=>[
    ...card(40,24,280,212),t(60,40,200,16,c.ink,"Exporting video",true),
    ...range(3).flatMap((i)=>[t(60,76+i*44,160,13,c.ink,["Render","Encode","Package"][i]),t(260,76+i*44,44,12,c.muted,["Done","45%","Wait"][i]),
      r(60,98+i*44,240,8,c.soft,4),...(i<2?[r(60,98+i*44,i?108:240,8,i?c.accent:c.success,4)]:[])]),
    ...box(112,204,136,24,c.danger),t(148,210,80,12,c.danger,"Cancel")]);
}
