package p;

import static java.util.Arrays.asList;
import static java.util.Arrays.sort;
import static java.util.Collections.sort;
import static p.Firsts.asList;
import static p.Firsts.find;
import static p.Iters.find;
import static p.Iters.*;
import static p.Statics.*;
import static p.Statics.hidden;
import static p.Statics.Sub.hidden;

import java.util.ArrayList;
import java.util.Comparator;
import java.util.List;

public class Main {
  static <E> List<E> of(E[] a) {
    return asList(a);
  }

  static <E> List<E> of(E e, E[] a) {
    return asList(e, a);
  }

  static <E> E first(List<E> l) {
    return find(l.iterator());
  }

  static <E> E firstOf(List<E> l) {
    return find(l);
  }

  static <E> void sorted(ArrayList<E> l, Comparator<E> c) {
    sort(l, c);
  }

  public static void main(String[] args) {
    System.out.println(of(new String[] {"a", "b"}));
    System.out.println(of("a", new String[] {"b", "c"}));
    System.out.println(first(of(new String[] {"c"})));
    System.out.println(firstOf(of(new String[] {"d"})));
    ArrayList<String> l = new ArrayList<>(of(new String[] {"z", "y"}));
    sorted(l, Comparator.naturalOrder());
    System.out.println(l);
    int[] ints = {3, 1, 2};
    sort(ints);
    System.out.println(ints[0] + " " + ints[2]);
    System.out.println(size(l) + " " + size("abc"));
    System.out.println(hidden("x"));
  }
}
