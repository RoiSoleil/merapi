package annotation.scope;

import java.lang.annotation.*;

@interface A {
    E value();
}

@A(red)
enum E {
    red, green, blue;
}

enum Color { red, green, blue }

@interface Colored {
    Color value();
}

@Colored(teal)
class Martian {
}

@Target({ElementType.TYPE_USE, ElementType.TYPE_PARAMETER})
@interface BoundColored {
    Color value();
}

class BoundWithValue<T extends @BoundColored(teal) Object> {}
