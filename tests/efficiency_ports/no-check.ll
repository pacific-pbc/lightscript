; Not linkable IR with no stack check, for the cc.lsc test: the nocheck
; rewrite finds no `define zeroext i1@<name>(i64%a){` and stops.
define void@lsc.retain(ptr%p){
%r=atomicrmw add ptr%p,i64 1 monotonic,align 8
ret void
}
define internal void@helper(ptr%p)noinline{
ret void
}
