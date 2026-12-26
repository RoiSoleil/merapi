package p;
import java.util.*;
public class CM extends AbstractSet<String> {
  protected final Map<String,String> _e;
  private CM(Map<String,String> m) { _e = m; }
  public CM() { this(new HashMap<>()); }
  public CM(CM p) { this(new HashMap<>()); if (p != null) setAll(p.pats()); }
  public CM(String... p) { this(new HashMap<>()); if (p != null && p.length > 0) setAll(p); }
  public CM(String p) { this(new HashMap<>()); add(p); }
  public boolean add(String p) { return true; }
  public String[] pats() { return null; }
  private void setAll(String[] c) { _e.clear(); addAll(c); }
  private void addAll(String[] c) { if (c != null) addAll(Arrays.asList(c)); }
  public int size() { return 0; }  public Iterator<String> iterator() { return null; }
}
