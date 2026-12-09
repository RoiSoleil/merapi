import java.lang.annotation.*;
@Retention(RetentionPolicy.RUNTIME) @Target(ElementType.TYPE_USE) @interface TA {}
class Foo { Foo(String s) {} }
class P {
    void test() {
        java.util.function.Function<String,Foo> a = @TA Foo::new;
        java.util.function.Function<String,Foo> b = Foo::<@TA String>new;
        java.util.function.Function<Object,String> c = @TA String::valueOf;
    }
}
