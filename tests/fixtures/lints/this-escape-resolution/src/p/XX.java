package p;
import java.util.*;
public class XX {
  interface L { void debug(String s, Object... a); boolean on(); }
  static L LOG;
  final Set<String> h = new HashSet<>();
  public XX(String a, List<List<?>> l) {
    try { if (l != null) { for (List<?> x : l) { int t = ((Number) x.get(0)).intValue(); switch (t) {
      case 1: { String n = x.get(1).toString(); if (LOG.on()) LOG.debug("a", a, n, this); addName(n); break; }
      case 2: { String n = x.get(1).toString(); if (LOG.on()) LOG.debug("b", a, n, this); addName(n); break; }
      default: break; } } }
      if (LOG.on()) LOG.debug("c", a, this);
    } catch (Exception e) { LOG.debug("z", e); }
  }
  protected void addName(String s) { h.add(s); }
}
