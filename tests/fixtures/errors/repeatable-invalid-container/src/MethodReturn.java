import java.lang.annotation.Repeatable;
import java.lang.annotation.Target;
import java.lang.annotation.ElementType;

@Repeatable(MethodContainer.class)
@Target(ElementType.TYPE_USE)
@interface MethodAnno {
    int a();
}

@Target(ElementType.TYPE_USE)
@interface MethodContainer {
    MethodAnno value();
}

class MethodReturn {
    @MethodAnno @MethodAnno void m() {}
}
