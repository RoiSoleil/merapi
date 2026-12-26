import java.util.*; import java.util.function.*;
class G {
 static List raw() { return null; } static <T, C extends Collection<T>> C col(Supplier<C> s) { return null; } static <T> List<T> cp(Collection<? extends T> c) { return null; }
 static <T> T sup(Supplier<T> s) { return null; } static <T extends Comparable<? super T>> T maxW(Collection<? extends T> c) { return null; }
 void m(boolean b, List<String> l) {
  (b ? List.of("p") : new ArrayList<>(raw())).zz();
  (b ? List.of("p") : raw()).zz();
  (b ? l : raw()).zz();
  (b ? raw() : l).zz();
  (b ? l : new ArrayList(raw())).zz();
  (b ? l : new ArrayList<>(raw())).zz();
  (b ? new ArrayList<>(raw()) : l).zz();
  (b ? l : cp(raw())).zz();
  (b ? l : new ArrayList<>(raw()) { }).zz();
  (b ? new ArrayList<String>() : new ArrayList<>(raw())).zz();
  (b ? new ArrayList<String>() : raw()).zz();
  (switch (1) { case 1 -> l; default -> new ArrayList<>(raw()); }).zz();
  (switch (1) { case 1 -> l; case 2 -> l; default -> raw(); }).zz();
  (b ? 1 : raw()).zz();
  new ArrayList<>(raw()).zz();
  new ArrayList<>(raw()) { }.zz();
  (b ? col(ArrayList<String>::new) : new ArrayList<>(raw())).zz();
  new ArrayList<>(col(ArrayList<String>::new)).zz();
 }
}
