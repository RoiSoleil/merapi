import java.util.List;
import java.util.Set;

public class Main {
  interface DTO {}

  interface Task {}

  interface TaskDTO extends DTO {}

  static class DTOModule<T, U extends DTO> {}

  static class TaskDTOModule<T extends Task, U extends TaskDTO> extends DTOModule<T, U> {}

  static class Converter<T, U extends DTO> {
    final int n;

    Converter(Set<? extends DTOModule<? extends T, ? extends U>> modules) {
      n = modules.size();
    }
  }

  interface Fn1<A, B> {
    B apply(A a);
  }

  interface CoProduct2<A, B, CP2 extends CoProduct2<A, B, ?>> {
    <R> R match(Fn1<? super A, ? extends R> aFn, Fn1<? super B, ? extends R> bFn);
  }

  interface CoProduct3<A, B, C, CP3 extends CoProduct3<A, B, C, ?>> {
    <R> R match(Fn1<? super A, ? extends R> aFn, Fn1<? super B, ? extends R> bFn, Fn1<? super C, ? extends R> cFn);

    default CoProduct2<A, B, ? extends CoProduct2<A, B, ?>> converge(
        Fn1<? super C, ? extends CoProduct2<A, B, ?>> convergenceFn) {
      return match(Choice2::a, Choice2::b, convergenceFn::apply);
    }
  }

  abstract static class Choice2<A, B> implements CoProduct2<A, B, Choice2<A, B>> {
    static <A, B> Choice2<A, B> a(A a) {
      return new Choice2<A, B>() {
        public <R> R match(Fn1<? super A, ? extends R> aFn, Fn1<? super B, ? extends R> bFn) {
          return aFn.apply(a);
        }
      };
    }

    static <A, B> Choice2<A, B> b(B b) {
      return new Choice2<A, B>() {
        public <R> R match(Fn1<? super A, ? extends R> aFn, Fn1<? super B, ? extends R> bFn) {
          return bFn.apply(b);
        }
      };
    }
  }

  static final class Three implements CoProduct3<String, Integer, Long, Three> {
    public <R> R match(Fn1<? super String, ? extends R> aFn, Fn1<? super Integer, ? extends R> bFn, Fn1<? super Long, ? extends R> cFn) {
      return cFn.apply(3L);
    }
  }

  interface Co<A, B, CP extends Co<A, B, ?>> {}

  static <A, B, X extends Co<A, B, ?>> Co<A, B, ? extends Co<A, B, ?>> widen(X x) {
    return x;
  }

  static int count(Set<? extends DTOModule<? extends Task, ? extends TaskDTO>> modules) {
    return modules.size();
  }

  public static void main(String[] args) {
    Set<TaskDTOModule<?, ?>> modules = Set.of(new TaskDTOModule<Task, TaskDTO>());
    Converter<Task, TaskDTO> c = new Converter<>(modules);
    System.out.println(c.n + " " + count(modules));
    String r = new Three().converge(l -> Choice2.b(l.intValue())).match(a -> "A" + a, b -> "B" + b);
    System.out.println(r);
    System.out.println(widen(new Co<String, Integer, Co<String, Integer, ?>>() {}) != null);
    List<? extends Enum<?>> e = List.of(Thread.State.NEW);
    System.out.println(e);
  }
}
