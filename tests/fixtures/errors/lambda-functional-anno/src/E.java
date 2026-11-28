@FunctionalInterface
interface Bad { void a(); void b(); }

@FunctionalInterface
interface None { }

@FunctionalInterface
interface Good { void a(); boolean equals(Object o); default void d() {} }

@FunctionalInterface
class E {
}
