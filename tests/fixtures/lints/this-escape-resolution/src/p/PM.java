package p;
import java.util.*;
public class PM extends HashMap<String,String> {
  public PM(String s) { this(); new Parser().clause(); }
  public PM() { }
  protected String uniqueKey(String k) { return k; }
  class Parser { Map<String,String> d = new HashMap<>();
    void clause() { put(uk("z"), "x"); }
    private String uk(String key) { return d.compute(key, (k, v) -> PM.this.uniqueKey(v == null ? k : v + 1)); }
  }
}
