import java.lang.annotation.*;
import java.util.List;

@interface Params {
    int value(int x);
}

@interface Generic<T> {
    int value();
}

@interface Extends extends Runnable {
}

@interface Throws {
    int value() throws Exception;
}

@interface GenericElement {
    <T> int value();
}

@interface BadTypes {
    List<String> list();
    Object object();
    int[][] matrix();
    Thread.State state();
    Class<? extends Number>[] classes();
}

@interface Clash {
    int hashCode();
    String toString();
    Class<?> annotationType();
}

@interface Cyclic {
    Cyclic self();
}

@interface CycleA {
    CycleB b();
}

@interface CycleB {
    CycleA[] a();
}

@interface WrongDefault {
    int value() default "x";
    String name() default 1;
    Class<?> type() default 3;
}

interface NotAnnotation {
    int x() default 1;
}

@Retention(RetentionPolicy.RUNTIME)
@Repeatable(Container.class)
@Documented
@Inherited
@interface Element {
}

@Retention(RetentionPolicy.CLASS)
@Target(ElementType.TYPE)
@interface Container {
    Element[] value();
    int other();
}

@Repeatable(WrongValue.class)
@interface Element2 {
}

@interface WrongValue {
    int value();
}

class Decls {
    void m() {
        @interface Local { }
    }
}
