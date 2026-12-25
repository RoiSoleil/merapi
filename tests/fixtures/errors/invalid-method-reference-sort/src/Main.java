import java.util.*; import static java.util.Comparator.comparingInt;
class Main { static class S { }
  void a(List<S> l) { l.sort(comparingInt(S::nope)); }
}
