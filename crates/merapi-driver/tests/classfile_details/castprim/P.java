package castprim;
import java.lang.annotation.*;
@Target({ElementType.TYPE_USE}) @Retention(RetentionPolicy.RUNTIME) @interface D {}
class P {
    long a(int i) { return (@D long) i; }
    int b(int i) { return (@D int) i; }
    Integer c(int i) { return (@D Integer) i; }
    int d(Integer i) { return (@D int) i; }
    long e() { return (@D long) 5; }
    Object f() { return (@D String) "x"; }
    Object g() { return (@D Object) "x"; }
    static final int K = 3;
    int h() { return (@D int) K; }
    Object k(Object o) { return (@D String) o; }
    Object l(java.util.List<String> o) { return (@D String) o.get(0); }
    Object m(java.util.List<String> o) { return (@D Object) o.get(0); }
    Object n(String s) { return (@D Object) s.trim(); }
    int p(Object o) { return (@D int) (Integer) o; }
    double q(int i) { return (@D double) (@D long) i; }
    Object r(int[] a) { return (@D Object) a[0]; }
    Object s(Object o) { return (@D String) null; }
}
