public class Main {
    record Version(int major, int minor, int micro) implements Comparable<Version> {
        static Version current() {
            return new Version(1, 2);
        }

        public Version(int major, int minor) {
            this(major, minor, 0);
        }

        public int compareTo(Version o) {
            return Integer.compare(major, o.major);
        }

        Version(String s) {
            this(Integer.parseInt(s), 0);
        }
    }

    public static void main(String[] args) {
        System.out.println(Version.current() + " " + new Version("3").compareTo(Version.current()));
    }
}
