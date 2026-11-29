; Not linkable IR: the lines that plain-counts.pl and no-stack-checks.pl
; rewrite, for the cc.lsc test.
define zeroext i1@stack_check(i64%a){
ret i1 true
}
define void@lsc.retain(ptr%p){
%r=atomicrmw add ptr%p,i64 1 monotonic,align 8
ret void
}
define void@lsc.release(ptr%p){
%s=atomicrmw sub ptr%p,i64 1 acq_rel,align 8
ret void
}
define void@bzero(ptr%p,i64%n){
ret void
}
define internal void@helper(ptr%p)noinline{
%c=call i1@stack_check(i64 64)
ret void
}
define internal void@"lsc.main"()noinline{
ret void
}
