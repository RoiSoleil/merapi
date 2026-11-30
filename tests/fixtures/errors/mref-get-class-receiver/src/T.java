import java.util.Optional;
import java.util.function.Function;
import java.util.function.Supplier;

class T {
  abstract static class Parent {}

  static class Child extends Parent {}

  void wrong(Parent p) {
    Function<Child, Class<? extends Child>> f = Parent::getClass;
    Optional<Class<? extends Child>> o = Optional.of(p).map(Parent::getClass);
    Supplier<Class<? extends Child>> s = p::getClass;
    Optional<Class<? extends String>> x = Optional.of(new Object()).map(Object::getClass);
  }
}
