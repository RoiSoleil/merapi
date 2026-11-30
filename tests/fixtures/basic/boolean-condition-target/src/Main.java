import java.util.HashMap;
import java.util.Map;

public class Main {
  static final Map<String, Object> PROPS = new HashMap<>();

  @SuppressWarnings("unchecked")
  static <T> T get(String key) {
    return (T) PROPS.get(key);
  }

  static <T> T invoke(Object target, String name) {
    @SuppressWarnings("unchecked")
    T t = (T) PROPS.get(name);
    return t;
  }

  public static void main(String[] args) {
    PROPS.put("on", true);
    PROPS.put("off", false);
    if (get("on")) {
      System.out.println("if");
    }
    int n = 0;
    while (get("off")) {
      n++;
    }
    do {
      n++;
    } while (get("off"));
    for (int i = 0; get("off"); i++) {
      n += i;
    }
    assert get("on");
    String status = invoke(null, "on") ? "terminated" : "shutting down";
    System.out.println(n + " " + status);
    boolean flag = args.length == 0;
    if (flag ? get("on") : get("off")) {
      System.out.println("poly");
    }
    Object o = "text";
    if (o instanceof String s ? s.isEmpty() : get("on")) {
      System.out.println("binding");
    } else {
      System.out.println("no binding");
    }
    boolean b = flag ? get("off") : false;
    System.out.println(b);
    String r = switch (o) {
      case String s when get("on") -> "guard " + s;
      default -> "default";
    };
    System.out.println(r);
  }
}
