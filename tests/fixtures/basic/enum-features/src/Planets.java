import java.util.*;

interface Describable { String describe(); }

enum Planet implements Describable {
    MERCURY(3.303e+23, 2.4397e6),
    EARTH(5.976e+24, 6.37814e6) {
        public String describe() { return "home " + super.describe(); }
    },
    JUPITER(1.9e+27, 7.1492e7);

    private final double mass;
    private final double radius;
    static final double G = 6.67300E-11;
    private static final Map<String, Planet> BY_NAME = new HashMap<>();
    static {
        for (Planet p : values()) BY_NAME.put(p.name().toLowerCase(), p);
    }

    Planet(double mass, double radius) {
        this.mass = mass;
        this.radius = radius;
    }

    double surfaceGravity() { return G * mass / (radius * radius); }
    public String describe() { return name() + "/" + ordinal(); }
    static Planet byName(String n) { return BY_NAME.get(n); }
}

public class Planets {
    enum Level { LOW, MEDIUM, HIGH;
        Level next() { return values()[(ordinal() + 1) % values().length]; }
    }
    interface Holder { enum Kind { A, B } }

    static String rule(Level l) {
        String r;
        switch (l) {
            case LOW -> r = "low";
            case MEDIUM, HIGH -> r = "not low";
            default -> r = "?";
        }
        return r;
    }

    static int planet(Planet p) {
        switch (p) {
            case EARTH: return 3;
            case JUPITER: return 5;
        }
        return 0;
    }

    public static void main(String[] args) {
        for (Planet p : Planet.values()) {
            System.out.printf("%s %.2f %s %d%n", p, p.surfaceGravity(), p.describe(), planet(p));
        }
        System.out.println(Planet.byName("earth") + " " + Planet.valueOf("JUPITER").compareTo(Planet.EARTH));
        EnumSet<Level> set = EnumSet.of(Level.LOW, Level.HIGH);
        EnumMap<Level, String> map = new EnumMap<>(Level.class);
        for (Level l : Level.values()) map.put(l, rule(l) + ":" + l.next());
        System.out.println(set + " " + map + " " + EnumSet.allOf(Holder.Kind.class));
        enum Local { X, Y }
        System.out.println(Local.Y.ordinal() + " " + Local.valueOf("X") + " " + Planet.EARTH.getClass() + " " + Planet.EARTH.getDeclaringClass());
        try {
            Level.valueOf("NONE");
        } catch (IllegalArgumentException e) {
            System.out.println(e.getMessage());
        }
    }
}
