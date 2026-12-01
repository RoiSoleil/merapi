package p;

import hidden.Secret;

@hidden.Doc(Secret.class)
@hidden.Plain
public record R(Secret h, hidden.Secret.Nested in) {
    @hidden.Doc
    public void m(R this, Secret.Nested x) {
    }

    public @interface A {
        Class<?> v() default Secret.class;
    }
}
