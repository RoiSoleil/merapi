public class Main {
    public static void main(String[] args) {
        char c = 'a';
        int code = c;
        System.out.println(code);
        System.out.println((char) (c + 25));
        String word = "Merapi";
        String rev = "";
        for (int i = word.length() - 1; i >= 0; i--) rev += word.charAt(i);
        System.out.println(rev);
        int vowels = 0;
        for (char ch : word.toCharArray()) {
            if (ch == 'e' || ch == 'a' || ch == 'i') vowels++;
        }
        System.out.println(vowels);
        char up = Character.toUpperCase('q');
        System.out.println(up);
        System.out.println(Character.isDigit('7'));
        char d = '0';
        d += 5;
        System.out.println(d);
        System.out.println('x' > 'a');
        System.out.println((int) '\n');
        char[] alphabet = new char[26];
        for (int i = 0; i < 26; i++) alphabet[i] = (char) ('A' + i);
        System.out.println(new String(alphabet, 0, 5));
        System.out.println("café 中");
    }
}
