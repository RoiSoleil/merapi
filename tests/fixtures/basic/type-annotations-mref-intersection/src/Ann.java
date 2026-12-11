import java.lang.annotation.*;
import java.util.function.*;
@Target({ElementType.TYPE_USE}) @Retention(RetentionPolicy.RUNTIME) @interface A {}
@Target({ElementType.TYPE_USE}) @Retention(RetentionPolicy.RUNTIME) @interface B {}
@Target({ElementType.TYPE_USE}) @Retention(RetentionPolicy.RUNTIME) @interface C {}
class T {
    String m() { return ""; }
    static String sm() { return ""; }
    static long widen(long l) { return l; }
    static String join(String... parts) { return ""; }
    Supplier<String> s1 = ((@A T) this)::m;
    Function<Long, Long> s3 = T::<@A Long>widen;
    Supplier<String> s4 = T::join;
    String joinI(String... parts) { return ""; }
    Supplier<String> s5 = ((@A T) this)::joinI;
}
interface I1 {}
interface I2 {}
class Ann4 {
    Object m(Object o) {
        return ((@A I1 & @A I2) o);
    }
    Object n(Object o) {
        return (@A I1) o;
    }
}
class Dims {
    @A String[] a1;
    String @A [] a2;
    @A String @A [] a3;
    String @A [] @A [] a4;
    @A String[][] a5;
    String[][] @A [] a6;
    String a7 @A [] @B [];
    String @A [] a8 @B [] @C [];
    void m(@A String @A [] p, String q @A [], String r @A [] @B [], @A String[] mp @B []) {
        String @A [] local1 = null;
        String @A [] @A [] local2 = null;
        @A String @A [] local3 = null;
        String local4 @A [] @B [] = null;
        String @A [] local5 @B [] @C [] = null;
    }
    @A String @A [] ret() { return null; }
    String @A [] @A [] ret2() { return null; }
    String ret3() @A [] @B [] { return null; }
    void va1(String @A[] @B... p) {}
    void va2(@A String @B[] @C... p) {}
    void va3(String @A[] @B[] @C... p) {}
}
