import java.util.ArrayList;
import java.util.List;
import java.util.Optional;
import java.util.function.Function;
import java.util.function.Supplier;
import java.util.stream.Collectors;
import java.util.stream.Stream;

public class Main {
  abstract static class Parent {}

  static class Child extends Parent {}

  interface Shape {}

  static final class Square implements Shape {}

  Child getChild() {
    return new Child();
  }

  Optional<Class<? extends Parent>> childClass() {
    return Optional.ofNullable(getChild()).map(Child::getClass);
  }

  Supplier<Class<? extends Main>> self() {
    return this::getClass;
  }

  static List<Class<? extends Shape>> shapes(List<Shape> shapes) {
    return shapes.stream().map(Shape::getClass).collect(Collectors.toList());
  }

  @SuppressWarnings("rawtypes")
  static Class<? extends List> rawList(List l) {
    Function<List, Class<? extends List>> f = List::getClass;
    return f.apply(l);
  }

  public static void main(String[] args) {
    Main m = new Main();
    System.out.println(m.childClass().map(Class::getSimpleName).orElse("none"));
    System.out.println(m.self().get().getSimpleName());
    List<Shape> shapes = new ArrayList<>();
    shapes.add(new Square());
    System.out.println(shapes(shapes).get(0).getSimpleName());
    System.out.println(rawList(new ArrayList<String>()).getSimpleName());
    Child c = new Child();
    Supplier<Class<? extends Child>> bound = c::getClass;
    System.out.println(bound.get().getSimpleName());
    System.out.println(Stream.of(c).map(Child::getClass).findFirst().get().getSimpleName());
  }
}
