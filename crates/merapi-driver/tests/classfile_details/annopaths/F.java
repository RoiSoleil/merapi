package annopaths;
import java.lang.annotation.*;
import java.util.*;
@Target({ElementType.TYPE_USE}) @Retention(RetentionPolicy.RUNTIME) @interface D {}
@Target({ElementType.TYPE_USE}) @Retention(RetentionPolicy.RUNTIME) @interface E {}
class F {
    String @D [] fa, fb @E [];
    String @D [] fc @E [], fd;
    List<@D String> fe[], ff;
    @E String @D [] fg, fh [][];
    void m() {
        List<@D String> a[] = null, b = null;
        List<@D String> c = null, d[] = null;
        String @D [] e = null, f @E [] = null, g = null;
        String @D [] h @E [] = null, i = null;
        String @D [] j = null, k @E [][] = null;
        @E String @D [] l = null, n [][] = null;
        System.out.println(a + "" + b + c + d + e + f + g + h + i + j + k + l + n);
        for (String @D [] p = null, q [] = null; ; ) { System.out.println(p + "" + q); break; }
    }
}
