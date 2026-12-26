import java.util.*;
class Box<T> { Box(T v) { } Box(List<T> l, T t) { } }
class Nu<T extends Number> { Nu(T t) { } }
class A { Box<String> b = new Box<>(5); Nu<Integer> n = new Nu<>("a"); Box<String> c = new Box<>(List.of(1), "a"); Object o = new Nu<>("a"); Set<String> s = new HashSet<>(List.of(1)); void m(Box<String> b) { m(new Box<>(5)); b = new Box<>(5); } Box<String> r() { return new Box<>(5); } List<String> l = Arrays.asList(1); List<String> l2 = new ArrayList<>(Arrays.asList(1, 2)); }
class Ov { static void m(Box<String> b, int i) { } static void m(Box<Integer> b, String s) { } static void k(Box<String> b) { } static void k(String s) { } static <T> void g(Box<String> b, T t) { } static void v(Box<String>... b) { } void t() { m(new Box<>(5), 1); m(new Box<>(5), 2.0); k(new Box<>(5)); g(new Box<>(5), 1); v(new Box<>(5), null); k((new Box<>(1))); } }
