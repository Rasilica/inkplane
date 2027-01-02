function blocksPack({add,r,t,e,c,g,s}){
  const card=(x,y,w,h)=>r(x,y,w,h,c.bg,16,s)
  const times=(n,f)=>Array.from({length:n},(_,i)=>f(i))

  // Dashboard charts and stats
  add("Weekly Bar Chart","주간 막대 차트",()=>[card(16,16,328,220),t(32,32,200,16,c.ink,"Weekly visits",true),
    r(32,196,296,2,c.line),...[60,96,72,128,88,112,48].map((h,i)=>r(40+i*42,196-h,24,h,i===3?c.accent:c.muted,4)),
    ...["M","T","W","T","F","S","S"].map((d,i)=>t(46+i*42,208,20,12,c.muted,d))])
  add("Line Trend Plot","추세 점 그래프",()=>[card(16,16,328,220),t(32,32,180,16,c.ink,"Revenue trend",true),
    ...times(4,i=>r(32,72+i*40,296,2,c.line)),
    ...[176,152,160,120,132,96,72].map((y,i)=>e(40+i*44,y,12,12,c.accent)),t(32,208,100,12,c.muted,"Jan"),t(296,208,40,12,c.muted,"Jul")])
  add("Donut Share Summary","도넛 비율 요약",()=>[card(16,16,328,200),...times(3,i=>{
      const start=[0,68,88][i],end=[68,88,100][i]
      const points=times(25,j=>{
        const angle=(start+(end-start)*j/24)*Math.PI/50
        return [5000+Math.round(5000*Math.sin(angle)),5000-Math.round(5000*Math.cos(angle)),0,0]
      })
      return {kind:"path",x:44,y:60,w:112,h:112,open:true,stroke:24,color:[c.accent,c.success,c.line][i],points}
    }),
    t(80,108,56,20,c.ink,"68%",true),...["Direct","Search","Social"].flatMap((n,i)=>[e(192,72+i*36,12,12,[c.accent,c.success,c.line][i]),t(216,70+i*36,100,14,c.ink,n)])])
  add("Activity Heatmap","활동 히트맵",()=>[card(16,16,328,208),t(32,32,200,16,c.ink,"Commit activity",true),
    ...times(40,i=>r(32+(i%10)*30,64+Math.floor(i/10)*30,24,24,[c.soft,c.line,c.accent,c.soft,c.success][(i*7)%5],4)),
    t(32,192,200,12,c.muted,"Last ten weeks")])
  add("Funnel Stages","전환 퍼널",()=>[card(16,16,328,224),...["Visitors 9200","Signups 3100","Trials 1200","Paid 420"].flatMap((n,i)=>[
    r(32+i*28,32+i*48,296-i*56,40,i===3?c.accent:c.soft,8),t(120,43+i*48,124,14,i===3?c.onAccent:c.ink,n,true)])])
  add("Metric Sparkline","지표 스파크라인",()=>[card(32,48,296,128),t(48,64,150,12,c.muted,"Active users"),
    t(48,88,140,24,c.ink,"24,810",true),t(48,136,140,12,c.success,"+12.4% this week"),
    ...[20,28,24,40,36,52,64].map((h,i)=>r(224+i*13,152-h,8,h,c.accent,4))])
  add("Quarter Goal Meter","분기 목표 게이지",()=>[card(16,48,328,136),t(32,64,180,16,c.ink,"Quarterly goal",true),
    t(280,64,52,16,c.accent,"74%",true),r(32,104,296,16,c.soft,8),r(32,104,219,16,c.accent,8),r(251,96,2,32,c.ink),
    t(32,144,240,12,c.muted,"$148k of $200k target")])
  add("Ranked Horizontal Bars","가로 순위 막대",()=>[card(16,16,328,216),t(32,32,180,16,c.ink,"Top regions",true),
    ...[["Seoul",200],["Tokyo",152],["Berlin",112],["Austin",72]].flatMap(([n,w],i)=>[t(32,72+i*40,64,12,c.muted,n),r(104,72+i*40,w,16,i?c.soft:c.accent,4)])])
  add("Stacked Budget Split","누적 예산 분할",()=>[card(16,32,328,168),t(32,48,200,16,c.ink,"Budget split",true),
    r(32,88,144,32,c.accent,8),r(176,88,88,32,c.success),r(264,88,64,32,c.line,8),
    ...["Product","Growth","Ops"].flatMap((n,i)=>[e(32+i*104,152,8,8,[c.accent,c.success,c.line][i]),t(48+i*104,148,72,12,c.ink,n)])])

  // Cards
  add("Pricing Plan Card","요금제 카드",()=>[card(72,8,216,244),t(96,24,120,14,c.muted,"Pro plan"),t(96,48,140,24,c.ink,"$18 / mo",true),
    ...["Unlimited files","Version history","Priority help"].flatMap((n,i)=>[e(96,100+i*30,12,12,c.success),t(120,97+i*30,148,12,c.ink,n)]),
    r(96,200,168,36,c.accent,8),t(140,210,100,14,c.onAccent,"Upgrade",true)])
  add("Profile Summary Card","프로필 카드",()=>[card(64,16,232,224),r(64,16,232,72,c.soft,16),e(148,52,64,64,c.accent),
    t(168,74,32,16,c.onAccent,"AK",true),t(124,128,130,16,c.ink,"Alex Kim",true),t(116,154,140,12,c.muted,"Product designer"),
    r(88,188,88,32,c.accent,8),t(108,197,56,12,c.onAccent,"Follow",true),r(184,188,88,32,c.soft,8),t(200,197,60,12,c.ink,"Message")])
  add("Event Date Card","일정 날짜 카드",()=>[card(16,64,328,112),r(32,80,72,80,c.soft,8),t(52,92,44,12,c.accent,"MAR",true),
    t(54,116,40,24,c.ink,"14",true),t(120,84,200,16,c.ink,"Design review",true),t(120,112,200,12,c.muted,"10:00 AM, Room 4"),
    ...times(3,i=>e(120+i*18,136,24,24,[c.accent,c.success,c.line][i]))])
  add("Notification Opt In","알림 허용 카드",()=>[card(48,16,264,224),e(148,32,64,64,c.soft),r(168,48,24,28,c.accent,12),r(160,72,40,4,c.accent,2),
    t(100,112,180,16,c.ink,"Stay in the loop",true),t(84,142,220,12,c.muted,"Get alerts on new replies"),
    r(72,172,216,32,c.accent,8),t(140,181,100,12,c.onAccent,"Allow alerts",true),t(152,216,70,12,c.muted,"Not now")])
  add("Testimonial Quote","고객 후기 카드",()=>[card(24,32,312,184),...times(5,i=>e(48+i*20,56,12,12,c.accent)),
    t(48,88,270,16,c.ink,"It cut our review time",true),t(48,112,270,16,c.ink,"from days to hours.",true),
    e(48,160,32,32,c.soft),t(92,160,160,14,c.ink,"Mina Park",true),t(92,180,160,12,c.muted,"Lead at Northwind")])
  add("Storage Usage Card","저장 공간 카드",()=>[card(48,32,264,184),r(72,56,48,40,c.soft,8),r(72,52,24,8,c.accent,4),
    t(136,56,150,16,c.ink,"Cloud drive",true),t(136,80,150,12,c.muted,"82 GB of 100 GB"),
    r(72,120,216,8,c.line,4),r(72,120,176,8,c.danger,4),r(72,152,216,40,c.soft,8),t(128,164,130,14,c.accent,"Free up space",true)])
  add("Checklist Onboarding","시작 체크리스트",()=>[card(32,16,296,224),t(52,32,180,16,c.ink,"Get started",true),t(268,34,44,12,c.muted,"2 of 4"),
    ...["Create workspace","Invite team","Import data","Publish page"].flatMap((n,i)=>[r(52,72+i*40,20,20,i<2?c.success:c.line,10),t(84,74+i*40,180,14,i<2?c.muted:c.ink,n)])])
  add("Destructive Confirm","프로젝트 삭제 확인",()=>[card(32,40,296,176),e(56,60,32,32,c.danger),t(69,66,12,16,c.onAccent,"!",true),
    t(100,67,180,16,c.ink,"Delete project?",true),t(56,112,250,12,c.muted,"This action cannot be undone."),
    r(104,160,96,36,c.soft,8),t(128,171,60,12,c.ink,"Cancel"),r(208,160,96,36,c.danger,8),t(234,171,56,12,c.onAccent,"Delete",true)])
  add("Coupon Ticket","쿠폰 티켓",()=>[r(24,64,312,128,c.accent,16,s),e(232,56,16,16,c.bg),e(232,184,16,16,c.bg),
    ...times(8,i=>r(239,80+i*12,2,6,c.onAccent)),t(48,84,160,24,c.onAccent,"30% OFF",true),t(48,124,170,12,c.onAccent,"On annual plans"),
    r(48,148,128,28,c.bg,4),t(64,155,100,12,c.ink,"SPRING30",true),t(268,120,52,14,c.onAccent,"Claim",true)])

  // Business data rows
  add("Invoice Row List","청구서 목록",()=>[card(8,32,344,184),...["INV-1042","INV-1043","INV-1044"].flatMap((n,i)=>[
    t(24,52+i*56,90,14,c.ink,n,true),t(24,72+i*56,90,12,c.muted,"Acme Co"),t(140,60+i*56,70,14,c.ink,"$1,240"),
    r(248,56+i*56,80,24,c.soft,12),t(268,62+i*56,52,12,i===2?c.danger:c.success,i===2?"Late":"Paid",true),r(24,92+i*56,312,2,c.line)])])
  add("Sortable Table Header","정렬 표 머리글",()=>[card(8,48,344,144),r(8,48,344,40,c.soft,8),t(24,61,70,12,c.ink,"Name",true),
    t(160,61,50,12,c.ink,"Role",true),t(264,61,50,12,c.ink,"Seats",true),r(314,64,10,3,c.accent),r(316,70,6,3,c.accent),
    ...[["Dana","Admin","12"],["Ravi","Editor","8"]].flatMap((row,i)=>[t(24,106+i*48,100,14,c.ink,row[0]),t(160,106+i*48,70,14,c.muted,row[1]),t(280,106+i*48,30,14,c.ink,row[2]),r(24,138+i*48,312,2,c.line)])])
  add("Selectable Task Rows","선택형 작업 행",()=>[card(8,40,344,176),...["Draft brief","Review mockups","Ship release"].flatMap((n,i)=>[
    r(16,48+i*56,328,48,i===1?c.soft:c.bg,8),r(32,62+i*56,20,20,i===1?c.accent:c.line,4),t(68,64+i*56,180,14,c.ink,n),e(304,60+i*56,24,24,[c.accent,c.success,c.muted][i])])])
  add("Kanban Lane Stack","칸반 열",()=>[r(64,8,232,244,c.soft,16),t(80,22,120,14,c.ink,"In progress",true),t(264,23,20,12,c.muted,"3"),
    ...["Fix login bug","Update docs","Add export"].flatMap((n,i)=>[r(76,52+i*64,208,56,c.bg,8,s),r(88,62+i*64,40,6,[c.danger,c.accent,c.success][i],3),t(88,80+i*64,180,12,c.ink,n)])])
  add("Audit Timeline","감사 타임라인",()=>[card(16,16,328,224),r(46,48,2,160,c.line),...["Order created","Payment received","Parcel shipped"].flatMap((n,i)=>[
    e(40,44+i*72,14,14,i===2?c.accent:c.success),t(72,40+i*72,200,14,c.ink,n,true),t(72,62+i*72,200,12,c.muted,["Mon 09:12","Mon 09:15","Tue 14:40"][i])])])
  add("Inventory Stock Rows","재고 현황 행",()=>[card(8,32,344,192),...["Desk lamp","Chair","Monitor arm"].flatMap((n,i)=>[
    r(24,48+i*56,40,40,c.soft,8),t(76,50+i*56,130,14,c.ink,n),t(76,72+i*56,100,12,i===1?c.danger:c.muted,["48 in stock","3 in stock","19 in stock"][i]),
    r(224,64+i*56,104,8,c.line,4),r(224,64+i*56,[88,12,48][i],8,i===1?c.danger:c.success,4)])])
  add("Approval Request Row","승인 요청 행",()=>[card(8,72,344,104),e(24,92,40,40,c.soft),t(36,104,20,14,c.ink,"J",true),
    t(76,90,160,14,c.ink,"Jun requests leave",true),t(76,112,160,12,c.muted,"Apr 2 to Apr 4"),
    r(152,136,84,30,c.soft,8),t(172,145,56,12,c.danger,"Deny"),r(248,136,88,30,c.success,8),t(266,145,64,12,c.onAccent,"Approve",true)])
  add("Bulk Action Bar","일괄 작업 바",()=>[r(8,96,344,64,c.ink,16,s),r(24,116,24,24,c.accent,4),t(60,120,100,14,c.bg,"4 selected",true),
    r(172,112,72,32,c.bg,8),t(186,122,54,12,c.ink,"Archive"),r(252,112,72,32,c.danger,8),t(268,122,50,12,c.onAccent,"Delete"),t(332,119,12,16,c.bg,"x")])

  // Mobile navigation
  add("Bottom Tab Bar","하단 탭 바",()=>[r(8,168,344,72,c.bg,16,s),...["Home","Search","Inbox","Me"].flatMap((n,i)=>[
    r(36+i*86,180,28,24,i===0?c.accent:c.line,8),t(30+i*86,214,52,12,i===0?c.accent:c.muted,n)])])
  add("Center Action Dock","중앙 버튼 독",()=>[r(8,176,344,64,c.bg,32,s),e(148,144,64,64,c.accent),r(170,174,20,4,c.onAccent),r(178,166,4,20,c.onAccent),
    ...[40,100,240,300].map((x,i)=>i%2?e(x,196,24,24,c.muted):r(x,196,24,24,c.muted,4))])
  add("Large Title Header","큰 제목 헤더",()=>[card(8,32,344,160),t(24,48,60,14,c.accent,"Back"),e(304,44,28,28,c.soft),
    t(24,88,200,24,c.ink,"Messages",true),r(24,136,312,40,c.soft,8),e(40,149,12,12,c.muted),t(64,149,160,12,c.muted,"Search threads")])
  add("Side Drawer Menu","사이드 서랍 메뉴",()=>[r(0,0,360,260,c.line),r(0,0,232,260,c.bg,0,s),e(20,20,40,40,c.accent),t(72,32,120,14,c.ink,"Studio",true),
    ...["Overview","Projects","Billing","Settings"].flatMap((n,i)=>[r(12,80+i*44,208,36,i===1?c.soft:c.bg,8),r(28,90+i*44,16,16,i===1?c.accent:c.muted,4),t(56,91+i*44,120,14,c.ink,n)])])
  add("Segmented Switcher","분절 전환 탭",()=>[r(24,104,312,48,c.soft,24),r(28,108,100,40,c.bg,20,s),
    t(62,121,44,12,c.ink,"Day",true),t(160,121,48,12,c.muted,"Week"),t(260,121,56,12,c.muted,"Month")])
  add("Step Pager Controls","단계 이동 컨트롤",()=>[card(8,152,344,88),...times(4,i=>r(144+i*20,168,i===1?16:8,8,i===1?c.accent:c.line,4)),
    t(32,204,60,14,c.muted,"Skip"),r(232,192,104,36,c.accent,18),t(268,203,48,14,c.onAccent,"Next",true)])
  add("Action Bottom Sheet","하단 액션 시트",()=>[r(0,0,360,260,c.line),r(0,56,360,204,c.bg,24,s),r(160,68,40,4,c.muted,2),
    ...["Share link","Duplicate","Move to folder","Remove"].flatMap((n,i)=>[r(24,92+i*40,24,24,c.soft,8),t(64,96+i*40,180,14,i===3?c.danger:c.ink,n)])])
  add("Breadcrumb Path","경로 탐색줄",()=>[card(8,96,344,56),t(24,117,48,12,c.muted,"Home"),t(76,117,10,12,c.muted,"/"),
    t(94,117,56,12,c.muted,"Files"),t(154,117,10,12,c.muted,"/"),r(172,108,120,32,c.soft,8),t(184,117,100,12,c.ink,"Brand kit",true),e(312,112,24,24,c.accent)])

  // AI
  add("Prompt Composer","프롬프트 입력창",()=>[card(16,64,328,136),t(32,82,260,14,c.muted,"Ask anything about your data"),
    e(32,152,32,32,c.soft),r(42,167,12,2,c.ink),r(47,162,2,12,c.ink),r(76,154,80,28,c.soft,14),t(92,162,60,12,c.ink,"Model"),
    e(296,152,32,32,c.accent),t(307,160,14,14,c.onAccent,"^",true)])
  add("Chat Exchange","AI 대화 말풍선",()=>[r(128,24,216,48,c.accent,16),t(144,41,190,12,c.onAccent,"Summarize this report"),
    e(16,96,28,28,c.success),r(56,96,272,120,c.soft,16),t(72,112,240,12,c.ink,"Three points stand out:"),
    ...[220,184,204].flatMap((w,i)=>[e(72,143+i*24,6,6,c.accent),r(88,142+i*24,w,8,c.line,4)])])
  add("Reasoning Steps","추론 진행 단계",()=>[card(32,24,296,208),t(52,40,160,16,c.ink,"Working on it",true),
    ...["Read sources","Compare claims","Draft answer"].flatMap((n,i)=>[e(52,84+i*48,24,24,[c.success,c.accent,c.line][i]),t(92,89+i*48,180,14,i===2?c.muted:c.ink,n)]),
    r(63,108,2,24,c.line),r(63,156,2,24,c.line)])
  add("Suggestion Chips","추천 질문 칩",()=>[t(32,32,240,20,c.ink,"How can I help?",true),
    ...["Explain this chart","Write a follow up","Find open risks","Plan my week"].flatMap((n,i)=>[r(32,76+i*44,232,36,c.soft,18),e(48,88+i*44,12,12,c.accent),t(72,88+i*44,180,12,c.ink,n)])])
  add("Model Picker Menu","모델 선택 메뉴",()=>[card(48,16,264,224),...["Fast","Balanced","Deep"].flatMap((n,i)=>[
    r(60,28+i*68,240,60,i===1?c.soft:c.bg,8),t(76,40+i*68,120,14,c.ink,n,true),t(76,62+i*68,180,12,c.muted,["Quick replies","Everyday work","Hard problems"][i]),
    e(268,48+i*68,20,20,i===1?c.accent:c.line)])])
  add("Voice Listening Orb","음성 인식 화면",()=>[r(16,8,328,244,c.ink,24),e(116,32,128,128,c.accent),e(140,56,80,80,c.soft),
    ...[12,24,40,28,48,20,32,16].map((h,i)=>r(124+i*15,200-Math.floor(h/2),6,h,c.bg,3)),t(136,232,100,12,c.bg,"Listening")])
  add("Cited Answer Sources","출처 인용 답변",()=>[card(16,24,328,208),t(32,40,260,14,c.ink,"Sales rose 8% in March.",true),
    r(32,72,296,8,c.line,4),r(32,88,240,8,c.line,4),t(32,116,100,12,c.muted,"Sources"),
    ...["Ledger","CRM","Survey"].flatMap((n,i)=>[r(32+i*102,140,92,72,c.soft,8),e(44+i*102,152,20,20,c.accent),t(50+i*102,156,10,12,c.onAccent,String(i+1)),t(44+i*102,188,70,12,c.ink,n)])])
  add("Token Usage Meter","토큰 사용량",()=>[card(56,56,248,144),t(76,72,140,14,c.ink,"Context used",true),t(76,100,200,24,c.ink,"126k / 200k",true),
    ...times(16,i=>r(76+i*13,144,9,24,i<10?c.accent:c.line,2)),t(76,176,200,12,c.muted,"Resets with new chat")])
  add("Diff Suggestion Review","AI 수정안 검토",()=>[card(16,16,328,224),t(32,32,200,14,c.ink,"Suggested edit",true),
    r(32,64,296,40,c.soft,8),r(32,64,4,40,c.danger),t(48,78,260,12,c.danger,"- We will maybe ship soon"),
    r(32,112,296,40,c.soft,8),r(32,112,4,40,c.success),t(48,126,260,12,c.success,"+ We ship on Friday"),
    r(152,184,80,36,c.soft,8),t(168,195,56,12,c.ink,"Reject"),r(240,184,88,36,c.accent,8),t(260,195,58,12,c.onAccent,"Accept",true)])

  // Media
  add("Video Player Frame","비디오 플레이어",()=>[r(16,32,328,192,c.ink,16),e(152,88,56,56,c.accent),t(175,105,14,18,c.onAccent,">",true),
    r(32,184,296,4,c.muted,2),r(32,184,112,4,c.accent,2),e(138,180,12,12,c.bg),t(32,198,100,12,c.bg,"01:24"),t(288,198,44,12,c.bg,"03:40")])
  add("Audio Now Playing","음악 재생 카드",()=>[card(64,8,232,244),r(100,24,160,112,c.soft,16),e(144,44,72,72,c.accent),e(168,68,24,24,c.bg),
    t(120,148,160,16,c.ink,"Night Drive",true),t(136,172,100,12,c.muted,"Lumen"),r(88,196,184,4,c.line,2),r(88,196,72,4,c.accent,2),
    e(160,208,40,40,c.accent),r(173,220,4,16,c.onAccent),r(183,220,4,16,c.onAccent),t(112,220,20,14,c.ink,"<<"),t(228,220,20,14,c.ink,">>")])
  add("Photo Mosaic","사진 모자이크",()=>[r(16,16,192,152,c.soft,12),e(48,48,32,32,c.accent),r(64,112,112,56,c.line,28),
    r(216,16,128,72,c.accent,12),r(216,96,128,72,c.line,12),r(16,176,104,64,c.success,12),r(128,176,104,64,c.muted,12),
    r(240,176,104,64,c.ink,12),t(272,200,56,16,c.bg,"+24",true)])
  add("Story Avatar Rail","스토리 레일",()=>[card(8,72,344,120),...["You","Sora","Leo","Ivy"].flatMap((n,i)=>[
    e(24+i*82,88,64,64,i?c.accent:c.line),e(28+i*82,92,56,56,c.bg),e(32+i*82,96,48,48,c.soft),t(40+i*82,164,48,12,c.ink,n)])])
  add("Podcast Episode Row","팟캐스트 에피소드",()=>[card(8,64,344,128),r(24,80,96,96,c.accent,12),e(56,100,32,48,c.onAccent),r(70,148,4,16,c.onAccent),
    t(136,84,180,14,c.ink,"Episode 18",true),t(136,108,190,12,c.muted,"Designing calm tools"),
    e(136,140,36,36,c.soft),t(149,149,14,14,c.accent,">",true),t(188,152,80,12,c.muted,"42 min")])
  add("Upload Queue","업로드 대기열",()=>[card(16,24,328,208),t(32,40,160,14,c.ink,"Uploading 3 files",true),
    ...["clip.mp4","cover.png","voice.wav"].flatMap((n,i)=>[r(32,76+i*52,36,36,c.soft,8),t(80,76+i*52,160,12,c.ink,n),
      r(80,100+i*52,208,6,c.line,3),r(80,100+i*52,[208,136,48][i],6,i?c.accent:c.success,3),t(304,92+i*52,20,12,c.muted,"x")])])
  add("Timeline Clip Editor","클립 타임라인",()=>[r(8,48,344,168,c.ink,12),t(24,64,100,12,c.bg,"00:12:08",true),
    ...times(6,i=>r(24+i*52,96,48,48,i%2?c.muted:c.soft,4)),r(24,160,200,24,c.success,4),r(232,160,104,24,c.accent,4),
    r(150,84,2,116,c.danger),e(145,80,12,12,c.danger)])
}
