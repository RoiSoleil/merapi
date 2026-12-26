import java.util.*; import java.util.function.*;
class U1 {
 static <T, C extends Collection<T>> C col(Supplier<C> s) { return null; } static <T extends Comparable<? super T>> T maxW(Collection<? extends T> c) { return null; } static <T> T first(Iterable<T> c) { return null; } static <T> T id(T t) { return t; } static <T> List<T> cp(Collection<? extends T> c) { return null; }
 static List raw() { return null; } static <T> T pick(T a, T b) { return b; }
 void m() {
  String a = maxW(new ArrayList<>(col(HashSet::new)));
  String b = maxW(cp(col(HashSet::new)));
  String c = first(new ArrayList<>(col(HashSet::new)));
  List<String> d = new ArrayList<>(col(HashSet::new));
  List<String> e = cp(col(HashSet::new));
  String f = first(cp(col(HashSet::new)));
  String g = first(col(HashSet::new));
  String h = first(pick(new ArrayList<>(col(TreeSet::new)), cp(List.of("p"))));
  String i = first(pick(cp(col(TreeSet::new)), cp(List.of("p"))));
  String j = first(pick(cp(col(ArrayList<String>::new)), cp(List.of("p"))));
 }
}
