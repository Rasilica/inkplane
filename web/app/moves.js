// Names for how things move, wherever they are chosen.
import { t } from './dom.js'

export const EFFECTS = [['INSTANT_TRANSITION', '바로 바꾸기'], ['DISSOLVE', '디졸브'], ['SMART_ANIMATE', '스마트 애니메이션'], ['MOVE_FROM_RIGHT', '오른쪽에서 들어오기'], ['MOVE_FROM_LEFT', '왼쪽에서 들어오기'], ['MOVE_FROM_BOTTOM', '아래에서 들어오기'], ['MOVE_FROM_TOP', '위에서 들어오기'], ['MOVE_OUT_TO_RIGHT', '오른쪽으로 나가기'], ['MOVE_OUT_TO_LEFT', '왼쪽으로 나가기'], ['MOVE_OUT_TO_BOTTOM', '아래로 나가기'], ['MOVE_OUT_TO_TOP', '위로 나가기'], ['PUSH_FROM_RIGHT', '왼쪽으로 밀기'], ['PUSH_FROM_LEFT', '오른쪽으로 밀기'], ['PUSH_FROM_BOTTOM', '위로 밀기'], ['PUSH_FROM_TOP', '아래로 밀기'], ['SLIDE_FROM_RIGHT', '오른쪽에서 덮기'], ['SLIDE_FROM_LEFT', '왼쪽에서 덮기'], ['SLIDE_FROM_BOTTOM', '아래에서 덮기'], ['SLIDE_FROM_TOP', '위에서 덮기']]
export const EASINGS = [['OUT_CUBIC', '천천히 끝내기'], ['IN_CUBIC', '천천히 시작'], ['INOUT_CUBIC', '천천히 시작하고 끝내기'], ['LINEAR', '일정하게'], ['OUT_BACK_CUBIC', '지나쳤다 돌아오기'], ['IN_BACK_CUBIC', '물러났다 가기'], ['INOUT_BACK_CUBIC', '물러났다 지나치기'], ['GENTLE_SPRING', '스프링']]

/** Options of a list in the language of the window. */
export const named = list => list.map(([v, name]) => [v, t(name)])
