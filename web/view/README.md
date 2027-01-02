# Inkplane 문서 뷰어

파일을 수정할 필요가 없는 팀원에게 `Inkplane-viewer.html`을 전달하세요. 파일을 두 번 클릭하고 **파일 선택**을 누르거나, `.inkplane` 또는 `.fig` 문서를 화면에 놓으면 됩니다. 인터넷이나 별도 서버가 필요 없습니다. 편집기가 저장하는 현재 형식의 문서를 지원합니다. 예전 JSON 문서는 먼저 편집기에서 열고 새 형식으로 저장하세요.

페이지 목록에서 화면을 고릅니다. 마우스 휠로 확대·축소하고 드래그로 이동합니다. 캔버스에 포커스를 두면 방향키와 `+`, `-`, `0`(화면 맞춤)을 쓸 수 있습니다. ⓘ에서 함께 배포하는 글꼴과 라이브러리의 라이선스를 확인할 수 있습니다.

## 사내 페이지에 넣기

부모 페이지와 뷰어를 **같은 출처**에서 HTTP 또는 HTTPS로 제공합니다. 로컬 파일로 열 때는 부모 페이지와 통신하지 않습니다. 아래 코드는 이미 접근 권한을 확인해 둔 `Blob`을 받습니다. 뷰어는 URL을 가져오지 않습니다.

```js
function showDesign(file) {
  const frame = document.createElement('iframe')
  frame.title = '디자인 검토'
  frame.width = '840'
  frame.height = '560'
  const origin = location.origin
  const send = data => frame.contentWindow.postMessage(data, origin)
  function onMessage(event) {
    if (event.origin !== origin || event.source !== frame.contentWindow) return
    if (event.data?.type === 'inkplane:ready') send({ type: 'inkplane:open', file })
    if (event.data?.type === 'inkplane:error') console.warn(event.data.code)
  }
  window.addEventListener('message', onMessage)
  frame.src = '/Inkplane-viewer.html'
  document.body.append(frame)
  return () => {
    window.removeEventListener('message', onMessage)
    frame.remove()
  }
}
```

| 부모가 보내는 `type` | 추가 필드 |
| --- | --- |
| `inkplane:open` | `file`에 비어 있지 않은 File, Blob 또는 ArrayBuffer |
| `inkplane:page` | `index`에 0부터 시작하는 페이지 번호 |
| `inkplane:zoom` | `scale`에 0.0001부터 128까지의 배율. 1은 100% |
| `inkplane:fit` | 없음 |

준비되면 `inkplane:ready`, 파일을 열면 `inkplane:opened`와 페이지 수 `count`, 페이지를 선택하면 `inkplane:page`와 `index`를 보냅니다. 오류는 `inkplane:error`의 `code`로 구별합니다. 파일을 열 수 없으면 `file`, 없는 페이지는 `page`, 출력 실패는 `draw`, 초기화 실패는 `engine`, 이전 작업이 끝나기 전이면 `busy`입니다. 페이지 이름과 파일 내용은 응답에 넣지 않습니다.

원본을 볼 수 있는 사람에게만 접근 권한을 주세요. 읽기 전용은 편집·저장 명령을 제공하지 않는다는 뜻입니다. 뷰어에 전달한 자료의 복사나 화면 캡처까지 막아 주지는 않습니다. 원본을 열어 둔 동안에는 이미지가 나중에 필요할 수 있으므로 디스크에서 교체하지 마세요.

## 빌드와 검사

저장소 루트에서 실행합니다. 결과물은 `engine/target/Inkplane-viewer.html`입니다. 뷰어만 만들 때는 첫 줄이면 됩니다. 테스트는 비교용 편집기도 사용합니다.

```sh
sh web/view/build.sh
sh window.sh
node --test web/view/test.mjs web/view/*.test.mjs
```

전용 Rust/WASM 빌드가 노출하는 호출은 `open`, `page`, `draw`, `out`, `out_len`으로 한정합니다. 편집기의 명령 실행기나 쓰기 함수를 연결한 모듈은 패키징 단계에서 거절합니다. 한 번에 그리는 화면은 최대 4,194,304픽셀입니다. 화면이 크면 출력 해상도를 낮춥니다. 최신 브라우저의 WebAssembly SIMD, Worker, DecompressionStream이 필요합니다.
