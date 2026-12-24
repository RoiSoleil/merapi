import java.util.*;
class Main<T extends Number, C extends Comparable<Integer>, S extends java.io.Serializable> {
    char a(Comparable<?> o) { return (char) o; }
    char b(Comparable<Character> o) { return (char) o; }
    int c(Comparable<?> o) { return (int) o; }
    int d(Comparable<? extends Integer> o) { return (int) o; }
    int e(Object o) { return (int) o; }
    int f(Number o) { return (int) o; }
    int g(java.io.Serializable o) { return (int) o; }
    int h(T o) { return (int) o; }
    int i(C o) { return (int) o; }
    int j(S o) { return (int) o; }
    int k(Comparable o) { return (int) o; }
    long l(Integer o) { return (long) o; }
    int m(Long o) { return (int) o; }
    int n(Comparable<String> o) { return (int) o; }
    int o(Comparable<? super Integer> o) { return (int) o; }
    <B extends Comparable<?>> int p(B o) { return (int) o; }
    int q(List<? extends Comparable<?>> o) { return (int) o.get(0); }
    <B extends Comparable<?>> boolean r(B o) { return (boolean) o; }
    <B extends Comparable<? extends Number>> int s(B o) { return (int) o; }
    <B extends Comparable<String>> int t(B o) { return (int) o; }
    <B extends Object & Comparable<?>> double u(B o) { return (double) o; }
}
