export function StageCaption({ items }: { items: string[] }) {
  if (items.length === 0) return null;
  return (
    <p className="data__caption stagecap" role="none">
      {items.map((item) => (
        <span key={item} role="paragraph">
          {item}
        </span>
      ))}
    </p>
  );
}
