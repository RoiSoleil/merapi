import java.util.ArrayList;
import java.util.List;

public class Main {
    static int loop(boolean a, boolean b, String v) {
        int n = 0;
        for (int i = 0; i < 3; i++) {
            if (a) {
                if (b) {
                    try {
                        n += Integer.parseInt(v);
                    } catch (RuntimeException exp) {
                    }
                }
            } else if (!"yes".equals(v)) {
                continue;
            }
            n++;
        }
        return n;
    }

    static String branches(int k, String v) {
        String r;
        if (k > 0) {
            try {
                r = "n" + Integer.parseInt(v);
            } catch (NumberFormatException e) {
                r = "bad";
            }
        } else {
            r = "neg";
        }
        return r;
    }

    static List<String> nested(List<String> in) {
        List<String> out = new ArrayList<>();
        for (String s : in) {
            if (s.length() > 1) {
                if (s.startsWith("x")) {
                    try {
                        out.add(String.valueOf(Integer.parseInt(s.substring(1))));
                    } catch (RuntimeException ignored) {
                    }
                } else {
                    try {
                        out.add(s.toUpperCase());
                    } finally {
                        out.add("|");
                    }
                }
            } else if (s.isEmpty()) {
                continue;
            } else {
                out.add("short");
            }
        }
        return out;
    }

    enum Kind { START, END, OTHER }

    static String process(Kind k, String name, String state) {
        StringBuilder log = new StringBuilder();
        switch (k) {
            case START:
                log.append("start ");
                if (state != null) {
                    if (name.equals("script"))
                        log.append("script");
                    else
                        log.append(state);
                }
                break;
            case END:
                log.append("end ");
                if (name.equals("br"))
                    return log.append("br").toString();
                break;
            default:
                log.append("other");
        }
        return log.toString();
    }

    static boolean same(java.util.Map<?, ?> map, java.util.Iterator<?> it) {
        try {
            while (it.hasNext()) {
                Object key = it.next();
                Object value = map.get(key);
                if (value == null) {
                    if (map.get(key) != null || !map.containsKey(key)) {
                        return false;
                    }
                } else if (!value.equals(key)) {
                    return false;
                }
            }
        } catch (final ClassCastException | NullPointerException ignored) {
            return false;
        }
        return true;
    }

    public static void main(String[] args) {
        System.out.println(process(Kind.START, "svg", "data"));
        System.out.println(process(Kind.START, "script", "data"));
        System.out.println(process(Kind.START, "x", null));
        System.out.println(process(Kind.END, "br", null));
        System.out.println(process(Kind.END, "p", null));
        System.out.println(process(Kind.OTHER, "p", null));
        System.out.println(same(java.util.Map.of("a", "a"), List.of("a").iterator()));
        System.out.println(same(java.util.Map.of("a", "b"), List.of("a").iterator()));
        System.out.println(same(java.util.Map.of("a", "a"), List.of("z").iterator()));
        System.out.println(loop(true, true, "2"));
        System.out.println(loop(true, true, "x"));
        System.out.println(loop(true, false, "x"));
        System.out.println(loop(false, true, "yes"));
        System.out.println(loop(false, false, "no"));
        System.out.println(branches(1, "7"));
        System.out.println(branches(1, "z"));
        System.out.println(branches(0, "7"));
        System.out.println(nested(List.of("x12", "xq", "ab", "", "c")));
    }
}
