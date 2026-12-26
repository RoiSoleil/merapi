import java.lang.annotation.ElementType;
import java.lang.annotation.Target;

class A {
    @Target(ElementType.TYPE_USE) @interface T { }
    @Target({ElementType.TYPE_USE, ElementType.RECORD_COMPONENT}) @interface R { }
    @Target(ElementType.FIELD) @interface F { }
    @Target(ElementType.LOCAL_VARIABLE) @interface L { }
    void a(@T java.util.Date... d) { }
    void c(java.util.@T Date... d) { }
    record C(@R java.util.Date... d) { }
    @R Thread.State d;
    @R java.util.Date[] e;
    boolean f = "" instanceof @F String s;
    boolean g = "" instanceof @L String s;
    java.util.function.Predicate<Object> h = o -> o instanceof @L String s;
}
