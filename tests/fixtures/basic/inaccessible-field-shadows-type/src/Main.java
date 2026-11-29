import p.Dto;

public class Main {
    public static void main(String[] args) {
        Dto.Statement s = Dto.Statement.make();
        System.out.println(s != null);
        System.out.println(Dto.Statement.kind);
        System.out.println(p.Dto.Item.kind);
        System.out.println(Dto.Open);
        System.out.println(new Dto().field());
    }
}
