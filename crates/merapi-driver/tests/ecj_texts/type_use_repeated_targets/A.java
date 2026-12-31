import java.lang.annotation.*;

@Target(ElementType.FIELD)
@interface A {}

class Main {
    <@A T> void one() {}

    <@A @A T> void two() {}
}
