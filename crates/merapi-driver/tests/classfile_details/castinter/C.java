package castinter;
import java.lang.annotation.*;
@Target({ElementType.TYPE_USE}) @Retention(RetentionPolicy.RUNTIME) @interface D {}
interface I1 {}
interface I2 {}
class C {
    Object a(String s) { return (@D Object) s; }
    Object b(String s) { return (@D String) s; }
    Object c(String s) { Object x = (@D CharSequence) s; return x; }
    Object d(Object o) { return (@D Object & I1 & @D I2) o; }
    Object e(Object o) { return (@D Object & I1) o; }
    Object f(I1 o) { return (@D I1 & @D I2) o; }
    Object g(I2 o) { return (@D I1 & I2) o; }
    long h(int i) { return (@D long) i; }
    Object k(String s) { return (@D Object) (@D CharSequence) s; }
}
