import static java.lang.StringTemplate.RAW;
public class Sur {
    public static void main(String[] args) {
        StringTemplate t = RAW."a\uD800b\{1}\uDC00\0z";
        for (String f : t.fragments()) { for (char c : f.toCharArray()) System.out.print((int) c + " "); System.out.println(); }
        System.out.println(java.util.FormatProcessor.FMT."\uD83D\uDE00%d\{2}");
    }
}
