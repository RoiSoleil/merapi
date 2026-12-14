package annoorder;
import java.lang.annotation.*;
import java.util.*;
@Target({ElementType.TYPE_USE}) @Retention(RetentionPolicy.RUNTIME) @interface D {}
@Target({ElementType.TYPE_USE}) @Retention(RetentionPolicy.RUNTIME) @interface E {}
class O {
    void m(Object o) {
        String @D [] a = (String @E []) o;
        for (@D String s : a) { Object x = (@E Object) s; @D Object y = x; System.out.println(y); }
        @D String b = (@E String) o;
        { @E String c = b; System.out.println(c); }
        @D Object d = new @E ArrayList<@D String>();
        System.out.println(d);
    }
    void n(Object o) {
        if (o instanceof @D String s) { @E String t = s; System.out.println(t); }
        @D String u = "";
        try { System.out.println(u); } catch (@D RuntimeException e) { @E Object v = e; System.out.println(v); }
    }
}
